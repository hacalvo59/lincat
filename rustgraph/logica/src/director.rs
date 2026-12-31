//! El director de relaciones (La norma, 7 bis). Hace lo que una base de datos al unir tablas,
//! **una sola vez, al cargar**:
//!
//! 1. por cada fila de Relaciones busca el widget en su catálogo y saca su nodo de Lógica;
//! 2. busca las funciones del nodo;
//! 3. busca en la app los destinos (`→ guardar`), las condiciones (`si hay_codigo`) y los
//!    paneles;
//! 4. revisa los topes que dependen de la pantalla (que las opciones de una caja entren);
//! 5. si algo falta, lo dice al leer, en castellano y con cómo arreglarlo;
//! 6. deja armado un **plan fijo** (arreglos fijos, ya unidos) y llena los tensores.
//!
//! **En marcha no busca nada** ([`Director::vuelta`]): en cada vuelta del ciclo T borra los
//! avisos de la vuelta anterior, pone qué opciones están habilitadas según las condiciones de
//! la app, corre el plan de cada widget (el de más arriba primero: si toma el suceso, los de
//! abajo no lo ven) y devuelve qué funciones de la app hay que correr. La app no ve eventos ni
//! ciclos: solo corre `guardar`.
//!
//! Los tensores: si son pocos, el director los guarda adentro (`[TensorWidget; N]`, como lo
//! chico de cualquier pieza); si son muchos, los da quien llama (`&mut [TensorWidget]`, del
//! tamaño que dice [`bytes_memoria`], pedido por `main`).

use crate::acomodo::{self, Acomodo, Reparto, MAX_HIJOS};
use crate::entrada::{Entrada, Suceso};
use crate::funciones::{funcion, Funcion};
use crate::nodos::{nodo, MAX_FUNCIONES};
use crate::pestanas;
use crate::relaciones::{Lugar, Opcion, Relacion, Relaciones, AVISOS_AL, MAX_ENTIDADES};
use crate::tensor::{self, c0, estado, Dir, TensorWidget, ALTO_RAYA, CAMBIO, CASILLAS, MATRICES, VIVO};
use crate::widgets::{def, Contenedor, Valor, ALTO_CABECERA, RELLENO};
use core::fmt::Write;
use motor::q64::Q64;
use crate::tensor::cn;
use rustgraph_catalogo::{aviso, capa, cat, variante, widget, Clave};
use rustgraph_teclado::codigo;
use rustgraph_texto::{ancho_texto_con, i64_a_dec, Fuente};

/// Nodos distintos a lo sumo en un plan.
pub const MAX_NODOS: usize = 16;
/// Paneles de la app a lo sumo.
pub const MAX_PANELES: usize = 16;
/// Condiciones de la app a lo sumo: una por bit de la máscara de la vuelta.
pub const MAX_CONDICIONES: usize = 128;
/// Textos de la app a lo sumo (los que cambian y se muestran: el modelo elegido…).
pub const MAX_TEXTOS: usize = 16;
/// Sin destino o sin condición.
pub const NINGUNO: u16 = u16::MAX;

/// Las medidas de la caja (las mismas que los menús de `rustgraph-interfaz`).
pub mod medida {
    /// El alto de una opción.
    pub const ALTO_OPCION: i64 = 30;
    /// Entre el borde de la caja y las opciones.
    pub const MARGEN: i64 = 6;
    /// El relleno del texto dentro de la opción.
    pub const RELLENO: i64 = 12;
    /// Entre el texto y su atajo.
    pub const ENTRE_ATAJO: i64 = 24;
    /// Entre la caja y el borde del panel.
    pub const SEPARACION: i64 = 8;
    /// El ancho de la franja del borde que la hace aparecer.
    pub const FRANJA: i64 = 24;
    /// El deslizador: entre el borde y el riel, a cada lado.
    pub const RIEL_MARGEN: i64 = 10;
    /// El deslizador: entre el riel y su texto, y entre el nombre y el número.
    pub const RIEL_TEXTO: i64 = 8;
    pub const ENTRE_NOMBRE_Y_NUMERO: i64 = 6;
    /// El fader (el deslizador parado): lo de arriba para el nombre, lo de abajo para el
    /// número, y el alto y el ancho más grande de su tapa.
    pub const FADER_ARRIBA: i64 = 24;
    pub const FADER_ABAJO: i64 = 30;
    pub const FADER_TAPA: i64 = 22;
    pub const FADER_TAPA_ANCHO: i64 = 44;
    /// El jog: el ancho de la cajita del número y lo que queda entre las partes.
    pub const JOG_CAJA: i64 = 64;
    pub const JOG_ENTRE: i64 = 8;
    /// La desplegable y el menú: entre la cabeza y la lista.
    pub const SEPARACION_LISTA: i64 = 4;
    /// El ancho mínimo de la lista de la desplegable y de la del menú.
    pub const ANCHO_LISTA_DESPLEGABLE: i64 = 120;
    pub const ANCHO_LISTA_MENU: i64 = 160;
    /// El diámetro del botón de cerrar de la ventana (centrado a lo alto en la cabecera y a esa
    /// misma distancia del borde derecho).
    pub const CERRAR: i64 = 24;
    /// El menú contextual: el alto de cada orden, entre el borde y las órdenes, el relleno del
    /// texto (a los dos lados y entre el texto y el atajo) y lo que suma al ancho.
    pub const ALTO_CONTEXTUAL: i64 = 26;
    pub const MARGEN_CONTEXTUAL: i64 = 4;
    pub const RELLENO_CONTEXTUAL: i64 = 12;
    pub const EXTRA_CONTEXTUAL: i64 = 16;
    /// El menú contextual con título: lo que ocupa el título arriba de las órdenes (con su
    /// raya fina debajo).
    pub const TITULO_CONTEXTUAL: i64 = 26;
    /// El menú contextual con dibujos: lo que ocupa el dibujo a la izquierda de cada texto.
    pub const ICONO_CONTEXTUAL: i64 = 24;
    /// El botón grande de la cinta: lo menos que mide a lo ancho.
    pub const ANCHO_GRANDE: i64 = 50;
    /// El botón chico de la cinta: el lado de su ícono y su alto.
    pub const LADO_CHICA: i64 = 16;
    pub const ALTO_CHICA: i64 = 20;
    /// La barra de menú: entre el título y su lista (lo que el título deja abajo en la barra),
    /// y el ancho mínimo de la lista.
    pub const SEPARACION_BARRA: i64 = 3;
    pub const ANCHO_LISTA_BARRA: i64 = 180;
    /// La ayuda del botón con ícono: entre el botón y la ayuda, el relleno del texto a cada
    /// lado y su alto.
    pub const SEPARACION_AYUDA: i64 = 6;
    pub const RELLENO_AYUDA: i64 = 8;
    pub const ALTO_AYUDA: i64 = 24;
    /// La ayuda: el texto, a esa distancia del borde de arriba.
    pub const ARRIBA_AYUDA: i64 = 4;
    /// La casilla: el lado del cuadrito y lo que queda entre él y su texto.
    pub const LADO_CASILLA: i64 = 20;
    pub const ENTRE_CASILLA: i64 = 8;
    /// El botón con ícono: el lado del dibujo y lo que queda entre él y su texto.
    pub const LADO_ICONO_BOTON: i64 = 18;
    pub const ENTRE_ICONO_BOTON: i64 = 8;
    /// El deslizador: el riel más chico que se le deja cuando se acomoda (desde la versión 26).
    pub const RIEL_MINIMO: i64 = 80;
}

/// El riel de un deslizador en `lugar`: a la izquierda, con lugar a la derecha para su nombre
/// (en la fuente normal o en negrita, la más ancha) y el número más largo (el máximo). Todo
/// adentro del lugar. (x, y, ancho, alto). Con la variante `RIEL`, el riel va de lado a lado.
pub fn riel_deslizador(lugar: [Q64; 4], etiqueta: &str, min: Q64, max: Q64, v: u8) -> [Q64; 4] {
    if v == variante::JOG {
        // El jog: la cajita del número a la izquierda, después el mínimo, el riel y el máximo.
        let [x, y, w, h] = lugar;
        let ancho_de = |n: Q64| {
            let mut b = [0u8; 20];
            let k = i64_a_dec(n.piso(), &mut b);
            ancho_texto_con(core::str::from_utf8(&b[..k]).unwrap_or(""), &Fuente::PEQUENA) as i64
        };
        let izquierda = medida::JOG_CAJA + medida::JOG_ENTRE + ancho_de(min) + medida::JOG_ENTRE;
        let derecha = medida::JOG_ENTRE + ancho_de(max);
        let ancho = (w.piso() - izquierda - derecha).max(0);
        return [x + Q64::de_entero(izquierda), y, Q64::de_entero(ancho), h];
    }
    if v == variante::FADER {
        // Parado: la zona es lo que recorre el medio de la tapa, de abajo (el mínimo) hacia
        // arriba (el máximo).
        let [x, y, w, h] = lugar;
        let alto = (h.piso() - medida::FADER_ARRIBA - medida::FADER_ABAJO - medida::FADER_TAPA).max(0);
        return [x, y + Q64::de_entero(medida::FADER_ARRIBA + medida::FADER_TAPA / 2), w, Q64::de_entero(alto)];
    }
    if v == variante::RIEL {
        // Solo el riel: de lado a lado, sin el nombre ni el número.
        let [x, y, w, h] = lugar;
        return [x + Q64::de_entero(medida::RIEL_MARGEN), y, Q64::de_entero((w.piso() - 2 * medida::RIEL_MARGEN).max(0)), h];
    }
    let [x, y, w, h] = lugar;
    let ancho = (w.piso() - 2 * medida::RIEL_MARGEN - texto_del_riel(etiqueta, max)).max(0);
    [x + Q64::de_entero(medida::RIEL_MARGEN), y, Q64::de_entero(ancho), h]
}

/// Lo que ocupa a la derecha del riel de un deslizador su texto: el nombre (en la fuente normal
/// o en negrita, la más ancha) y el número más largo (el máximo), con lo que va entre ellos.
fn texto_del_riel(etiqueta: &str, max: Q64) -> i64 {
    let mut b = [0u8; 20];
    let n = i64_a_dec(max.piso(), &mut b);
    let numero = core::str::from_utf8(&b[..n]).unwrap_or("");
    let nombre = ancho_texto_con(etiqueta, &Fuente::NORMAL).max(ancho_texto_con(etiqueta, &Fuente::NEGRITA)) as i64;
    medida::RIEL_TEXTO + nombre + medida::ENTRE_NOMBRE_Y_NUMERO + ancho_texto_con(numero, &Fuente::NORMAL) as i64
}

/// Los bytes que tiene que dar quien llama para `n` widgets.
pub const fn bytes_memoria(n: usize) -> usize {
    n * core::mem::size_of::<TensorWidget>()
}

/// Lo que la app le dice al director al cargar: sus funciones, sus condiciones y sus paneles,
/// por nombre. El número de una función o de una condición es su lugar en la lista.
#[derive(Copy, Clone, Debug)]
pub struct Aplicacion<'a> {
    pub funciones: &'a [&'static str],
    pub condiciones: &'a [&'static str],
    /// Los textos que cambian y se muestran (`atajo_de("modelo")`): sus nombres. Sus valores
    /// se dan con [`Director::poner_textos`] y al dibujar.
    pub textos: &'a [&'static str],
    pub paneles: &'a [(&'static str, [Q64; 4])],
    /// El ancho y el alto de la pantalla, en píxeles.
    pub pantalla: [Q64; 2],
}

/// Qué salió mal al cargar.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoError {
    /// Un widget apunta a un nodo que no existe (falla de RustGraph, no del programador).
    SinNodo,
    /// Un nodo usa una función que no existe (falla de RustGraph).
    SinFuncion,
    /// Demasiados nodos distintos para el plan.
    DemasiadosNodos,
    /// La app no tiene ese panel.
    SinPanel,
    /// La app no tiene esa función.
    SinDestino,
    /// La app no tiene esa condición.
    SinCondicion,
    /// La app no tiene ese texto.
    SinTexto,
    /// La app dio más textos de los que se guardan.
    DemasiadosTextos,
    /// La app no tiene ese número (`valor_de`; desde la versión 24).
    SinValor,
    /// La app dio más números de los que se guardan (desde la versión 24).
    DemasiadosValores,
    /// La app dio más funciones de las que entran junto con las acciones (desde la versión 28).
    DemasiadasFunciones,
    /// Hay más gráficos que corren de los que se guardan (desde la versión 24).
    DemasiadosGraficos,
    /// Un gráfico que corre no tiene memoria para sus valores de antes (desde la versión 24).
    SinMemoriaGrafico,
    /// La app dio más condiciones de las que entran en la máscara.
    DemasiadasCondiciones,
    /// La app dio más paneles de los que se guardan.
    DemasiadosPaneles,
    /// Las opciones de una caja no entran a lo alto.
    NoEntra,
    /// La caja no entra a lo ancho.
    MuyAncha,
    /// La lista de una desplegable o de un menú no entra hasta el pie de la pantalla.
    ListaNoEntra,
    /// Un widget no entra adentro de su panel, su ventana o su grilla.
    NoEntraAdentro,
    /// Lo de adentro de un contenedor que reparte no entra en su espacio (desde la versión 26).
    NoEntraReparto,
    /// Un contenedor que reparte lleva más hijos de los que reparte (desde la versión 26).
    DemasiadosHijos,
    /// Hay más widgets que tensores.
    FaltanTensores,
    /// La app dio más renglones de los que lleva el widget (las pestañas: 64).
    DemasiadosRenglones,
    /// La app dio renglones a un widget que no los lleva.
    NoLlevaRenglones,
    /// La app dio al árbol una fila más honda de lo que alcanza (63 carpetas adentro).
    NivelDeMas,
    /// El texto de un diálogo no entra (más bytes o más renglones de los que lleva).
    TextoDeMas,
    /// Un diálogo sin botones (sus opciones).
    SinBotones,
    /// Un texto para un campo con una letra que no va (de control, o un salto en uno de un renglón).
    CaracterNoVa,
    /// Las relaciones se declararon para una versión de los catálogos más nueva que la de este
    /// RustGraph (usan números que acá todavía no existen).
    OtraVersion,
    /// La app quiso mover un widget que no va en un lugar fijo (`Lugar::En`): ese lo coloca el
    /// director.
    NoEsFijo,
}

/// Bytes que alcanzan para escribir un [`ErrorCarga`] con nombres comunes.
pub const LARGO_MENSAJE: usize = 256;

/// Un error al cargar, con lo necesario para decirlo bien.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ErrorCarga {
    pub tipo: TipoError,
    /// La fila de Relaciones (la entidad).
    pub entidad: u8,
    /// El nombre que no se encontró, o el panel de la caja.
    pub nombre: &'static str,
    /// El nombre parecido que sí existe.
    pub sugerencia: Option<&'static str>,
    /// Cuántas hay y cuántas entran (opciones, widgets, condiciones…).
    pub tiene: usize,
    pub entran: usize,
}

impl ErrorCarga {
    const fn nuevo(tipo: TipoError, entidad: u8) -> Self {
        ErrorCarga { tipo, entidad, nombre: "", sugerencia: None, tiene: 0, entran: 0 }
    }

    /// Escribe qué pasó y cómo arreglarlo, en castellano, en `buf` ([`LARGO_MENSAJE`] bytes
    /// alcanzan para los nombres comunes). `Ok`, el mensaje entero; `Err`, lo que entró (cortado
    /// en un carácter entero): nunca se corta callado.
    pub fn escribir<'b>(&self, buf: &'b mut [u8]) -> Result<&'b str, &'b str> {
        let mut w = Escritor { buf, n: 0, cortado: false };
        let _ = self.decir(&mut w);
        let (n, cortado) = (w.n, w.cortado);
        let buf = w.buf;
        // Se corta en un carácter entero.
        let mut fin = n;
        while core::str::from_utf8(&buf[..fin]).is_err() {
            fin -= 1;
        }
        let texto = core::str::from_utf8(&buf[..fin]).unwrap_or("");
        if cortado { Err(texto) } else { Ok(texto) }
    }

    fn decir(&self, w: &mut Escritor) -> core::fmt::Result {
        let (n, t, e) = (self.nombre, self.tiene, self.entran);
        match self.tipo {
            TipoError::SinNodo => write!(w, "el widget de la fila {} apunta a un nodo de lógica que no existe; es una falla de RustGraph, avisá", self.entidad),
            TipoError::SinFuncion => write!(w, "el nodo de lógica del widget de la fila {} usa una función que no existe; es una falla de RustGraph, avisá", self.entidad),
            TipoError::DemasiadosNodos => write!(w, "hay más de {MAX_NODOS} nodos de lógica distintos en esta ventana; repartí los widgets en otra ventana"),
            TipoError::SinPanel => {
                write!(w, "no hay ningún panel «{n}» en la app")?;
                sugerir(w, self.sugerencia, "agregá el panel a la app o corregí el nombre")
            }
            TipoError::SinDestino => {
                write!(w, "no hay ninguna función «{n}» en la app")?;
                sugerir(w, self.sugerencia, "agregá la función a la app o corregí el nombre")
            }
            TipoError::SinCondicion => {
                write!(w, "no hay ninguna condición «{n}» en la app")?;
                sugerir(w, self.sugerencia, "agregá la condición a la app o corregí el nombre")
            }
            TipoError::SinTexto => {
                write!(w, "no hay ningún texto «{n}» en la app")?;
                sugerir(w, self.sugerencia, "agregá el texto a la app o corregí el nombre")
            }
            TipoError::DemasiadosTextos => write!(w, "la app tiene {t} textos y se guardan {e}; nombrá solo los que se muestran"),
            TipoError::SinValor => {
                write!(w, "no hay ningún número «{n}» en la app")?;
                sugerir(w, self.sugerencia, "agregá el número a los valores de la app o corregí el nombre")
            }
            TipoError::DemasiadosValores => write!(w, "la app tiene {t} números y se guardan {e}; nombrá solo los que se muestran"),
            TipoError::DemasiadasFunciones => write!(w, "la app tiene {t} funciones y entran {e}; repartilas en otra ventana"),
            TipoError::DemasiadosGraficos => write!(w, "hay {t} gráficos que corren y se guardan {e}; repartilos en otra ventana"),
            TipoError::SinMemoriaGrafico => write!(w, "el gráfico de la fila {} no tiene memoria para sus valores de antes; dásela con dar_historias (arrancar_app la pide sola)", self.entidad),
            TipoError::DemasiadasCondiciones => write!(w, "la app tiene {t} condiciones y entran {e}; juntá las que van siempre juntas"),
            TipoError::DemasiadosPaneles => write!(w, "la app tiene {t} paneles y se guardan {e}; nombrá solo los que llevan cajas"),
            TipoError::NoEntra => write!(w, "la lista de «{n}» tiene {t} opciones y entran {e} en su lugar (el panel de la caja, la zona del menú contextual); agrandalo o sacá {}", t.saturating_sub(e)),
            TipoError::NoEntraAdentro => write!(w, "«{n}» no entra adentro de su contenedor: se pasa {t} píxeles; agrandá el contenedor o achicá lo de adentro"),
            TipoError::NoEntraReparto => write!(w, "lo de adentro de «{n}» no entra: necesita {t} × {e} píxeles; agrandalo (o poné ese mínimo a la ventana con Director::minimo)"),
            TipoError::DemasiadosHijos => write!(w, "«{n}» reparte su espacio entre {t} widgets y reparte hasta {e}; agrupalos en otro panel adentro"),
            TipoError::ListaNoEntra => write!(w, "la lista de «{n}» tiene {t} opciones y entran {e} hasta el pie de la pantalla; subila o sacá {}", t.saturating_sub(e)),
            TipoError::MuyAncha => write!(w, "la lista de «{n}» no entra a lo ancho en su lugar (el panel de la caja, la zona del menú contextual); acortá los textos de sus opciones"),
            TipoError::FaltanTensores => write!(w, "hay {t} widgets y diste lugar para {e}; da más lugar (bytes_memoria)"),
            TipoError::DemasiadosRenglones => write!(w, "diste {t} renglones a «{n}» y lleva {e}; cerrá algunos (pestañas, carpetas) antes de abrir otro"),
            TipoError::NoLlevaRenglones => write!(w, "el widget de la fila {} no lleva renglones de la app (los llevan las pestañas, con poner_renglones, la lista, con poner_cuantos, el árbol, con poner_filas, el diálogo, con abrir_dialogo, el que pide un texto, con pedir_texto, el campo, con poner_texto, y el de una línea, con poner_texto o poner_linea)", self.entidad),
            TipoError::NivelDeMas => write!(w, "una fila de «{n}» está {t} carpetas adentro y el árbol llega hasta {e}"),
            TipoError::TextoDeMas => write!(w, "el texto de «{n}» ocupa {t} y entran {e}; acortalo"),
            TipoError::CaracterNoVa => write!(w, "el campo «{n}» no lleva letras de control (los saltos, solo si es de varios renglones): la del byte {t} no va"),
            TipoError::SinBotones => write!(w, "el diálogo «{n}» no tiene botones; escribí sus opciones debajo (de una a tres)"),
            TipoError::OtraVersion => write!(w, "las relaciones son de la versión {t} de los catálogos y este RustGraph tiene la {e}; actualizá RustGraph"),
            TipoError::NoEsFijo => write!(w, "«{n}» no va en un lugar fijo (Lugar::En): lo coloca el director, no la app"),
        }
    }
}

fn sugerir(w: &mut Escritor, s: Option<&str>, si_no: &str) -> core::fmt::Result {
    match s {
        Some(s) => write!(w, "; ¿quisiste decir «{s}»?"),
        None => write!(w, "; {si_no}"),
    }
}

/// Escribe en un arreglo fijo (sin memoria dinámica).
struct Escritor<'b> {
    buf: &'b mut [u8],
    n: usize,
    /// Algo no entró.
    cortado: bool,
}

impl Write for Escritor<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let cabe = (self.buf.len() - self.n).min(s.len());
        self.cortado |= cabe < s.len();
        self.buf[self.n..self.n + cabe].copy_from_slice(&s.as_bytes()[..cabe]);
        self.n += cabe;
        Ok(())
    }
}

/// Lo que devuelve una vuelta.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Salida {
    /// El suceso fue de un widget: la app no lo ve.
    pub tomado: bool,
    /// Las funciones de la app que hay que correr (su número en `Aplicacion::funciones`), en
    /// orden.
    pub correr: [u16; MAX_ENTIDADES],
    pub n: usize,
    /// El menú contextual que se llamó (un clic derecho en su zona, con su condición) y no
    /// apareció porque las órdenes que se ven no entran a lo alto en su zona: la app lo dice.
    pub no_entra: Option<u8>,
}

impl Salida {
    const fn vacia() -> Self {
        Salida { tomado: false, correr: [NINGUNO; MAX_ENTIDADES], n: 0, no_entra: None }
    }

    /// Las funciones a correr.
    pub fn funciones(&self) -> &[u16] {
        &self.correr[..self.n]
    }
}

/// No hace nada: el relleno del plan.
fn nada(_: &mut TensorWidget, _: &Entrada) {}

/// Las primeras `n` opciones (bit k = la opción k).
const fn todas(n: usize) -> u128 {
    if n >= 128 { u128::MAX } else { (1u128 << n) - 1 }
}

/// Junta los bits de `bits` que están en `vis`, en orden: el k-ésimo de `vis` pasa al bit k.
const fn juntar(bits: u128, vis: u128) -> u128 {
    let (mut r, mut v, mut k) = (0u128, vis, 0);
    while v != 0 {
        let b = v.trailing_zeros();
        if bits & (1 << b) != 0 {
            r |= 1 << k;
        }
        v &= v - 1;
        k += 1;
    }
    r
}

/// El número del `k`-ésimo bit encendido de `vis` (contando desde 0), si hay tantos.
const fn nesima(vis: u128, k: u32) -> Option<u32> {
    let mut v = vis;
    let mut i = 0;
    while i < k && v != 0 {
        v &= v - 1;
        i += 1;
    }
    if v == 0 { None } else { Some(v.trailing_zeros()) }
}

/// ¿Es un diálogo (el de siempre o el que pide un texto)?
const fn es_dialogo(w: u8) -> bool {
    w == widget::DIALOGO || w == widget::PEDIR
}

/// Lo que muestra un renglón de una caja en este momento.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Renglon<'t> {
    pub texto: &'t str,
    /// El atajo o el texto de la app ("" si no tiene).
    pub atajo: &'t str,
    pub habilitado: bool,
}

/// El director, con su plan fijo ya armado. `S`: los tensores, propios o prestados.
pub struct Director<'a, S, const R: usize, const O: usize> {
    rel: &'a Relaciones<R, O>,
    tensores: S,
    n: usize,
    /// Los nodos del plan, ya convertidos en funciones.
    plan: [[Funcion; MAX_FUNCIONES]; MAX_NODOS],
    largo: [u8; MAX_NODOS],
    numero_nodo: [u8; MAX_NODOS],
    n_nodos: usize,
    /// Por entidad: su nodo en el plan y su destino.
    nodo_de: [u8; R],
    destino: [u16; R],
    /// Por entidad: la condición que la habilita y la que la deja alternada.
    si_de: [u16; R],
    activo_de: [u16; R],
    /// Por entidad: adónde lleva cada aviso propio (cerrar, movido, menú…).
    al_de: [[u16; AVISOS_AL]; R],
    /// Por opción: su destino, su condición, la de la opción que va en su lugar y su destino,
    /// y el texto de la app que muestra como atajo.
    op_destino: [u16; O],
    op_si: [u16; O],
    op_alt_si: [u16; O],
    op_alt_destino: [u16; O],
    op_atajo_de: [u16; O],
    /// El texto de la app que va en lugar del texto de cada opción (`texto_de`), o `NINGUNO`.
    op_texto_de: [u16; O],
    /// Por opción: la condición sin la cual no se ve (en el menú contextual).
    op_ver: [u16; O],
    /// Por entidad: el texto de la app que es su título (el menú contextual), y si alguna de
    /// sus opciones se esconde.
    titulo_de: [u16; R],
    con_ver: [bool; R],
    /// Los menús contextuales cuyas órdenes a la vista no entran a lo alto en su zona (bit e).
    no_entra: u128,
    /// Por entidad: la condición sin la cual no se ve (con lo de adentro).
    ver_de: [u16; R],
    /// El ancho de cada texto de la app (lo que hace falta para colocar).
    ancho_texto: [i64; MAX_TEXTOS],
    /// Lo mismo, en la fuente normal (los atajos del menú contextual).
    ancho_texto_normal: [i64; MAX_TEXTOS],
    /// Lo mismo, en negrita (el título del menú contextual).
    ancho_texto_negrita: [i64; MAX_TEXTOS],
    paneles: [(&'static str, [Q64; 4]); MAX_PANELES],
    n_paneles: usize,
    pantalla: [Q64; 2],
    /// Por entidad que apila (panel, ventana): el alto ya ocupado adentro, al colocar.
    apilado: [i64; R],
    /// Por widget adentro de un contenedor que reparte: el lugar que le tocó al repartir (lo
    /// arma el contenedor al colocarse, antes que a sus hijos).
    repartido: [Option<[i64; 4]>; R],
    /// Por divisor: la posición de la raya con que se colocaron sus lados (si cambia, se
    /// vuelven a colocar al final de la vuelta).
    partido: [i64; R],
    /// El que tomó el clic: hasta que se suelta el botón, el ratón es suyo primero (arrastrar
    /// una raya, un deslizador o un nodo por encima de otros). `NINGUNO` si no hay.
    captura: u16,
    /// Por widget de lugar fijo: el rectángulo que le dio la app después de cargar
    /// ([`Director::poner_lugar`]); si no le dio ninguno, el declarado.
    puesto: [Option<[Q64; 4]>; R],
}

impl<'a, S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>, const R: usize, const O: usize> Director<'a, S, R, O> {
    /// Une las tablas, revisa todo y llena los tensores. Lo que falte lo dice acá.
    pub fn cargar(rel: &'a Relaciones<R, O>, app: &Aplicacion, tensores: S) -> Result<Self, ErrorCarga> {
        // Un número nunca cambia lo que significa: lo declarado con una versión igual o más
        // vieja vale; con una más nueva puede usar números que acá no existen.
        if rel.version() > rustgraph_catalogo::VERSION {
            return Err(ErrorCarga { tiene: rel.version() as usize, entran: rustgraph_catalogo::VERSION as usize, ..ErrorCarga::nuevo(TipoError::OtraVersion, 0) });
        }
        let n = rel.len();
        if tensores.as_ref().len() < n {
            return Err(ErrorCarga { tiene: n, entran: tensores.as_ref().len(), ..ErrorCarga::nuevo(TipoError::FaltanTensores, 0) });
        }
        if app.textos.len() > MAX_TEXTOS {
            return Err(ErrorCarga { tiene: app.textos.len(), entran: MAX_TEXTOS, ..ErrorCarga::nuevo(TipoError::DemasiadosTextos, 0) });
        }
        if app.condiciones.len() > MAX_CONDICIONES {
            return Err(ErrorCarga { tiene: app.condiciones.len(), entran: MAX_CONDICIONES, ..ErrorCarga::nuevo(TipoError::DemasiadasCondiciones, 0) });
        }
        if app.paneles.len() > MAX_PANELES {
            return Err(ErrorCarga { tiene: app.paneles.len(), entran: MAX_PANELES, ..ErrorCarga::nuevo(TipoError::DemasiadosPaneles, 0) });
        }
        let mut d = Director {
            rel,
            tensores,
            n,
            plan: [[nada as Funcion; MAX_FUNCIONES]; MAX_NODOS],
            largo: [0; MAX_NODOS],
            numero_nodo: [0; MAX_NODOS],
            n_nodos: 0,
            nodo_de: [0; R],
            destino: [NINGUNO; R],
            si_de: [NINGUNO; R],
            activo_de: [NINGUNO; R],
            al_de: [[NINGUNO; AVISOS_AL]; R],
            op_destino: [NINGUNO; O],
            op_si: [NINGUNO; O],
            op_alt_si: [NINGUNO; O],
            op_alt_destino: [NINGUNO; O],
            op_atajo_de: [NINGUNO; O],
            op_texto_de: [NINGUNO; O],
            op_ver: [NINGUNO; O],
            titulo_de: [NINGUNO; R],
            con_ver: [false; R],
            no_entra: 0,
            ver_de: [NINGUNO; R],
            ancho_texto: [0; MAX_TEXTOS],
            ancho_texto_normal: [0; MAX_TEXTOS],
            ancho_texto_negrita: [0; MAX_TEXTOS],
            paneles: [("", [Q64::CERO; 4]); MAX_PANELES],
            n_paneles: app.paneles.len(),
            pantalla: app.pantalla,
            apilado: [0; R],
            repartido: [None; R],
            partido: [0; R],
            captura: NINGUNO,
            puesto: [None; R],
        };
        d.paneles[..app.paneles.len()].copy_from_slice(app.paneles);
        for e in 0..n {
            d.unir(e as u8, app)?;
        }
        d.colocar_todos()?;
        // Lo que va a los lados de un divisor tiene que entrar con la raya en cualquier lugar.
        for e in 0..n as u8 {
            if d.es_divisor(e) && d.divisor_de(e).is_none() {
                d.probar_divisor(e)?;
            }
        }
        Ok(d)
    }

    fn es_divisor(&self, e: u8) -> bool {
        self.widget(e) == Some(widget::DIVISOR)
    }

    /// El de afuera de `e`, si va adentro de otro (en un panel, una celda o un lado).
    fn afuera_de(&self, e: u8) -> Option<u8> {
        match self.rel.fila(e)?.lugar {
            Lugar::Dentro { de, .. } | Lugar::Celda { de, .. } | Lugar::Lado { de, .. } => Some(de),
            _ => None,
        }
    }

    /// ¿Va `e` adentro de `de` (directamente o adentro de algo que va adentro)?
    fn desciende(&self, e: u8, de: u8) -> bool {
        let mut e = e;
        while let Some(a) = self.afuera_de(e) {
            if a == de {
                return true;
            }
            e = a;
        }
        false
    }

    /// El divisor más cercano que tiene a `e` adentro, si hay.
    fn divisor_de(&self, e: u8) -> Option<u8> {
        let mut e = e;
        while let Some(a) = self.afuera_de(e) {
            if self.es_divisor(a) {
                return Some(a);
            }
            e = a;
        }
        None
    }

    /// Vuelve a colocar todo lo que va adentro del divisor `d` (en el orden de la tabla: lo de
    /// afuera antes que lo de adentro) y guarda la posición de la raya.
    fn recolocar_en(&mut self, d: u8) -> Result<(), ErrorCarga> {
        for e in d as usize + 1..self.n {
            if self.desciende(e as u8, d) {
                self.apilado[e] = 0;
            }
        }
        for e in d as usize + 1..self.n {
            if self.desciende(e as u8, d) {
                self.colocar(e as u8)?;
                if self.es_divisor(e as u8) {
                    self.partido[e] = crate::divisor::posicion(&self.tensores.as_ref()[e]);
                }
            }
        }
        self.partido[d as usize] = crate::divisor::posicion(&self.tensores.as_ref()[d as usize]);
        Ok(())
    }

    /// Prueba el divisor `d` con la raya en sus dos puntas (y, en cada una, los divisores que
    /// tiene adentro): si algo de un lado no entra, lo dice. Lo deja como estaba.
    fn probar_divisor(&mut self, d: u8) -> Result<(), ErrorCarga> {
        let casilla = Dir::nueva(capa::CONTENIDO, cn::VALOR);
        let antes = self.tensores.as_ref()[d as usize].leer(casilla);
        // La posición se recorta a lo que permite el área: cero es la punta de un lado y un
        // número enorme la del otro.
        for punta in [0, 1 << 40] {
            assert!(self.tensores.as_mut()[d as usize].escribir(casilla, Q64::de_entero(punta)));
            self.recolocar_en(d)?;
            for c in d as usize + 1..self.n {
                if self.divisor_de(c as u8) == Some(d) && self.es_divisor(c as u8) {
                    self.probar_divisor(c as u8)?;
                }
            }
        }
        assert!(self.tensores.as_mut()[d as usize].escribir(casilla, antes));
        self.recolocar_en(d)
    }

    /// Al final de la vuelta: si una raya se movió, lo de sus lados va a su nuevo lugar (se
    /// probó al cargar con la raya en sus dos puntas: siempre entra).
    fn seguir_divisores(&mut self) {
        for d in 0..self.n {
            if self.es_divisor(d as u8) && crate::divisor::posicion(&self.tensores.as_ref()[d]) != self.partido[d] {
                self.recolocar_en(d as u8).expect("lo de los lados se probó al cargar con la raya en sus dos puntas");
            }
        }
    }

    /// Une una fila: su nodo, su destino y los de sus opciones; y le da su tensor.
    fn unir(&mut self, e: u8, app: &Aplicacion) -> Result<(), ErrorCarga> {
        let fila = *self.rel.fila(e).expect("la fila existe");
        let w = def(fila.widget).expect("Relaciones solo acepta widgets del catálogo");
        let nd = nodo(w.logica).ok_or(ErrorCarga::nuevo(TipoError::SinNodo, e))?;
        // El nodo entra al plan una sola vez, por más widgets que lo usen.
        let i = match self.numero_nodo[..self.n_nodos].iter().position(|&k| k == nd.numero) {
            Some(i) => i,
            None => {
                if self.n_nodos >= MAX_NODOS {
                    return Err(ErrorCarga::nuevo(TipoError::DemasiadosNodos, e));
                }
                let i = self.n_nodos;
                for (k, &g) in nd.funciones.iter().enumerate() {
                    self.plan[i][k] = funcion(g).ok_or(ErrorCarga::nuevo(TipoError::SinFuncion, e))?;
                }
                self.largo[i] = nd.funciones.len() as u8;
                self.numero_nodo[i] = nd.numero;
                self.n_nodos += 1;
                i
            }
        };
        self.nodo_de[e as usize] = i as u8;
        self.destino[e as usize] = buscar_nombre(fila.destino, app.funciones, TipoError::SinDestino, e)?;
        self.si_de[e as usize] = buscar_nombre(fila.si, app.condiciones, TipoError::SinCondicion, e)?;
        self.activo_de[e as usize] = buscar_nombre(fila.activo_si, app.condiciones, TipoError::SinCondicion, e)?;
        self.titulo_de[e as usize] = buscar_nombre(fila.titulo_de, app.textos, TipoError::SinTexto, e)?;
        self.ver_de[e as usize] = buscar_nombre(fila.ver, app.condiciones, TipoError::SinCondicion, e)?;
        for (k, d) in fila.al.iter().enumerate() {
            self.al_de[e as usize][k] = buscar_nombre(d, app.funciones, TipoError::SinDestino, e)?;
        }
        for (k, o) in self.rel.opciones_de(e).enumerate() {
            let j = fila.primera as usize + k;
            self.op_destino[j] = buscar_nombre(o.destino, app.funciones, TipoError::SinDestino, e)?;
            self.op_si[j] = buscar_nombre(o.si, app.condiciones, TipoError::SinCondicion, e)?;
            self.op_alt_si[j] = buscar_nombre(o.en_lugar.si, app.condiciones, TipoError::SinCondicion, e)?;
            self.op_alt_destino[j] = buscar_nombre(o.en_lugar.destino, app.funciones, TipoError::SinDestino, e)?;
            self.op_atajo_de[j] = buscar_nombre(o.atajo_de, app.textos, TipoError::SinTexto, e)?;
            self.op_texto_de[j] = buscar_nombre(o.texto_de, app.textos, TipoError::SinTexto, e)?;
            self.op_ver[j] = buscar_nombre(o.ver, app.condiciones, TipoError::SinCondicion, e)?;
            self.con_ver[e as usize] |= self.op_ver[j] != NINGUNO;
        }
        if let Lugar::BordeDerecho(p) = fila.lugar {
            let nombres = self.nombres_paneles();
            buscar_nombre(p, nombres.as_slice(self.n_paneles), TipoError::SinPanel, e)?;
        }
        // El tensor: la carcasa del widget y la clave de su nodo.
        let t = &mut self.tensores.as_mut()[e as usize];
        *t = TensorWidget::nuevo();
        t.poner_bits(c0::ACTIVAS, w.activas as u128 | if w.nace_vivo { VIVO } else { 0 });
        assert!(t.poner_variante(capa::CONTENIDO, fila.variante));
        if fila.pildora {
            assert!(t.poner_variante(capa::BORDE, variante::PILDORA));
        }
        if fila.relieve {
            assert!(t.poner_variante(capa::SOMBRA, variante::RELIEVE));
        }
        if let Some(c) = fila.color {
            t.poner_color(c);
        }
        if let Some(sombra) = fila.sombra {
            t.poner_sombra(sombra);
        }
        if let Some(luz) = fila.luz {
            t.poner_luz(luz);
            t.con_bits(c0::ACTIVAS, 1 << capa::BRILLO, true);
        }
        if let Some(l) = fila.luz_que_corre {
            t.poner_luz_que_corre(l);
            t.con_bits(c0::ACTIVAS, 1 << capa::RESALTADO, true);
        }
        t.poner_bits(c0::LOGICA, Clave::nueva(cat::LOGICA, nd.numero).bits() as u128);
        t.poner_bits(c0::ACOMODO, fila.acomodo.map_or(0, |a| a.bits()) | fila.reparto.map_or(0, |r| r.bits()));
        if fila.widget == widget::PANEL && fila.variante == variante::VACIO {
            // El panel vacío solo agrupa: queda su transformación (su lugar), sin nada que pintar.
            t.poner_bits(c0::ACTIVAS, 1 << capa::TRANSFORMACION | if w.nace_vivo { VIVO } else { 0 });
        }
        if w.valor != Valor::Sin {
            assert!(t.poner_rango(fila.min, fila.max, fila.valor), "Relaciones revisa el rango y el valor");
        }
        if w.valor == Valor::Renglon {
            // Lo elegido es el valor: arrancan iguales.
            t.poner_entero(c0::ELEGIDO, fila.valor.piso());
        }
        t.poner_entero(c0::RENGLONES, fila.opciones as i64);
        let (alto, margen) = if fila.widget == widget::CONTEXTUAL { (medida::ALTO_CONTEXTUAL, medida::MARGEN_CONTEXTUAL) } else { (medida::ALTO_OPCION, medida::MARGEN) };
        assert!(t.escribir(Dir::c0(c0::ALTO_RENGLON), Q64::de_entero(alto)));
        assert!(t.escribir(Dir::c0(c0::MARGEN), Q64::de_entero(margen)));
        let mut rayas = 0u128;
        for (k, o) in self.rel.opciones_de(e).enumerate() {
            if o.raya {
                rayas |= 1 << k;
            }
        }
        t.poner_bits(c0::RAYAS, rayas);
        // Hasta la primera vuelta, se ven todas.
        t.poner_bits(c0::VISIBLES, todas(fila.opciones as usize));
        if fila.widget == widget::LISTA {
            // Sin filas: ninguna elegida, ningún clic antes.
            t.poner_entero(c0::ELEGIDO, tensor::NINGUNO);
            t.poner_entero_cn(cn::PEDIDO, tensor::NINGUNO);
            t.poner_entero_cn(cn::ULTIMO, tensor::NINGUNO);
            t.poner_entero_cn(cn::PUNTERO_X, tensor::SIN_PUNTERO);
            t.poner_entero_cn(cn::PUNTERO_Y, tensor::SIN_PUNTERO);
            t.poner_entero_cn(cn::UN_CLIC, fila.un_clic as i64);
            assert!(t.escribir(Dir::c0(c0::ALTO_RENGLON), Q64::de_entero(crate::lista::ALTO_FILA)));
        }
        if fila.widget == widget::ARBOL {
            // Sin filas: como la lista, y nada apretado.
            t.poner_entero(c0::ELEGIDO, tensor::NINGUNO);
            for c in [cn::PEDIDO, cn::DE, cn::ULTIMO, cn::APRETADA] {
                t.poner_entero_cn(c, tensor::NINGUNO);
            }
            t.poner_entero_cn(cn::PUNTERO_X, tensor::SIN_PUNTERO);
            t.poner_entero_cn(cn::PUNTERO_Y, tensor::SIN_PUNTERO);
            t.poner_entero_cn(cn::UN_CLIC, fila.un_clic as i64);
            assert!(t.escribir(Dir::c0(c0::ALTO_RENGLON), Q64::de_entero(crate::arbol::ALTO_FILA)));
        }
        if fila.widget == widget::PESTANAS {
            // Sin pestañas: ninguna elegida, ninguna apretada.
            t.poner_entero(c0::ELEGIDO, tensor::NINGUNO);
            pestanas::poner(t, cn::APRETADA, tensor::NINGUNO);
            pestanas::poner(t, cn::PEDIDO, tensor::NINGUNO);
            pestanas::poner(t, cn::DE, tensor::NINGUNO);
            t.poner_entero_cn(cn::PUNTERO_X, tensor::SIN_PUNTERO);
            t.poner_entero_cn(cn::PUNTERO_Y, tensor::SIN_PUNTERO);
        }
        if fila.widget == widget::CAMPO || fila.widget == widget::PEDIR {
            // Vacío, sin nada apretado.
            crate::campo::guardar(t, &rustgraph_entrada_texto::Campo::nuevo());
            t.poner_entero_cn(cn::APRETADA, 0);
        }
        if fila.widget == widget::LINEA {
            // Vacío.
            crate::linea::guardar(t, &rustgraph_entrada_texto::linea::CampoLinea::nuevo());
        }
        if fila.widget == widget::GLOBO {
            // Sin puntero: nada quieto todavía.
            t.poner_entero_cn(cn::PUNTERO_X, tensor::SIN_PUNTERO);
            t.poner_entero_cn(cn::PUNTERO_Y, tensor::SIN_PUNTERO);
        }
        if es_dialogo(fila.widget) {
            // Sin botones no se puede contestar.
            if fila.opciones == 0 {
                return Err(ErrorCarga { nombre: fila.etiqueta, ..ErrorCarga::nuevo(TipoError::SinBotones, e) });
            }
            t.poner_entero(c0::MARCADO, tensor::NINGUNO);
            t.poner_entero_cn(cn::PUNTERO_X, tensor::SIN_PUNTERO);
            t.poner_entero_cn(cn::PUNTERO_Y, tensor::SIN_PUNTERO);
        }
        if fila.icono != 0 {
            assert!(t.escribir(Dir::nueva(capa::CONTENIDO, cn::ICONO), Q64::de_entero(fila.icono as i64)));
        }
        Ok(())
    }

    fn nombres_paneles(&self) -> Nombres {
        let mut n = Nombres([""; MAX_PANELES]);
        for (i, p) in self.paneles[..self.n_paneles].iter().enumerate() {
            n.0[i] = p.0;
        }
        n
    }

    /// Lo que se ve según las condiciones: un widget con `ver` está vivo mientras se cumpla, y
    /// lo de adentro de uno escondido también se esconde (y olvida el puntero y lo hundido).
    fn aplicar_ver(&mut self, condiciones: u128) {
        let mut oculto = 0u128;
        for e in 0..self.n {
            let afuera = self.afuera_de(e as u8);
            let por_afuera = afuera.is_some_and(|a| oculto & (1 << a) != 0);
            let v = self.ver_de[e];
            if v == NINGUNO && afuera.is_none_or(|a| !self.bajo_ver(a)) {
                continue;
            }
            let ve = !por_afuera && (v == NINGUNO || condiciones & (1 << v) != 0);
            if !ve {
                oculto |= 1 << e;
            }
            let t = &mut self.tensores.as_mut()[e];
            if t.visible() != ve {
                t.con_bits(c0::ACTIVAS, VIVO, ve);
                if !ve {
                    t.con_bits(c0::ESTADO, estado::ENCIMA | estado::PRESIONADO, false);
                }
            }
        }
    }

    /// ¿`e` o algo de afuera de él se esconde con una condición?
    fn bajo_ver(&self, e: u8) -> bool {
        let mut k = Some(e);
        while let Some(x) = k {
            if self.ver_de[x as usize] != NINGUNO {
                return true;
            }
            k = self.afuera_de(x);
        }
        false
    }

    /// Lo que mide a lo ancho un widget en una fila, si no dice otra cosa: el título de la
    /// barra, lo de su texto más el relleno; los botones de la cinta, lo de su texto (el
    /// grande, al menos 50; el chico, con su ícono al lado; la pestaña, con aire a los lados);
    /// la columna, lo de su más ancho; lo demás, su tamaño de siempre.
    fn ancho_natural(&self, e: u8, fila: &Relacion) -> i64 {
        let chico = |t: &str| ancho_texto_con(t, &Fuente::PEQUENA) as i64;
        match (fila.widget, fila.variante) {
            (widget::TITULO, _) => ancho_texto_con(fila.etiqueta, &Fuente::NORMAL) as i64 + 2 * medida::RELLENO,
            (widget::HERRAMIENTA, variante::GRANDE) => (chico(fila.etiqueta) + 12).max(medida::ANCHO_GRANDE),
            (widget::HERRAMIENTA, variante::CHICA) => chico(fila.etiqueta) + medida::LADO_CHICA + 12,
            (widget::HERRAMIENTA, variante::PESTANA) => chico(fila.etiqueta) + 28,
            (widget::COLUMNA, _) => (0..self.n as u8)
                .filter(|&k| matches!(self.rel.fila(k).map(|f| f.lugar), Some(Lugar::Dentro { de, .. }) if de == e))
                .map(|k| {
                    let f = *self.rel.fila(k).expect("la fila existe");
                    match f.lugar {
                        Lugar::Dentro { ancho, .. } if ancho > Q64::CERO => ancho.piso(),
                        _ => self.ancho_natural(k, &f),
                    }
                })
                .max()
                .unwrap_or(0),
            _ => def(fila.widget).expect("Relaciones solo acepta widgets del catálogo").tamano[0],
        }
    }

    /// Lo que mide a lo alto un widget en una columna, si no dice otra cosa: el botón chico de
    /// la cinta, [`medida::ALTO_CHICA`]; lo demás, su tamaño de siempre.
    fn alto_natural(&self, fila: &Relacion) -> i64 {
        match (fila.widget, fila.variante) {
            (widget::HERRAMIENTA, variante::CHICA) => medida::ALTO_CHICA,
            _ => def(fila.widget).expect("Relaciones solo acepta widgets del catálogo").tamano[1],
        }
    }

    /// Coloca todos, en el orden de la tabla (lo de afuera antes que lo de adentro).
    fn colocar_todos(&mut self) -> Result<(), ErrorCarga> {
        self.apilado = [0; R];
        self.repartido = [None; R];
        for e in 0..self.n {
            self.colocar(e as u8)?;
            if self.reparto_de(e as u8).is_some() {
                self.repartir_hijos(e as u8)?;
            }
            if self.es_divisor(e as u8) {
                self.partido[e] = crate::divisor::posicion(&self.tensores.as_ref()[e]);
            }
        }
        Ok(())
    }

    /// El reparto de una entidad, si es un contenedor que reparte (lo que guarda su casilla 31).
    fn reparto_de(&self, e: u8) -> Option<Reparto> {
        Reparto::de(self.tensores.as_ref()[e as usize].bits(c0::ACOMODO))
    }

    /// Lo que deja arriba un contenedor para su cabecera (la ventana).
    fn arriba_de(&self, e: u8) -> i64 {
        match self.rel.fila(e).and_then(|f| def(f.widget)).map(|w| w.contenedor) {
            Some(Contenedor::Pila { arriba }) => arriba,
            _ => 0,
        }
    }

    /// Los hijos de `e` que van adentro suyo (`Lugar::Dentro`), en el orden de la tabla: en
    /// `ks`. Da cuántos son (aunque no entren todos en `ks`).
    fn hijos_de(&self, e: u8, ks: &mut [u8; MAX_HIJOS]) -> usize {
        let mut n = 0;
        for k in e as usize + 1..self.n {
            if matches!(self.rel.fila(k as u8).map(|f| f.lugar), Some(Lugar::Dentro { de, .. }) if de == e) {
                if n < MAX_HIJOS {
                    ks[n] = k as u8;
                }
                n += 1;
            }
        }
        n
    }

    /// Cómo se porta `e` adentro de un contenedor que reparte. Un contenedor que no dice si se
    /// estira se estira si se estira algo de lo que lleva adentro (así una fila con algo que
    /// crece, adentro de una columna, crece con ella).
    fn acomodo_de(&self, e: u8) -> Acomodo {
        let b = self.tensores.as_ref()[e as usize].bits(c0::ACOMODO);
        if let Some(a) = Acomodo::de(b) {
            return a;
        }
        let mut a = Acomodo::QUIETO;
        if Reparto::de(b).is_some() {
            let mut ks = [0u8; MAX_HIJOS];
            let n = self.hijos_de(e, &mut ks).min(MAX_HIJOS);
            for &k in &ks[..n] {
                let h = self.acomodo_de(k);
                a.estirar_ancho |= h.estirar_ancho;
                a.estirar_alto |= h.estirar_alto;
            }
        }
        a
    }

    /// Lo menos que mide `e`: lo de [`Director::minimo`].
    fn minimo_de(&self, e: u8) -> (i64, i64) {
        let fila = *self.rel.fila(e).expect("la fila existe");
        let b = self.tensores.as_ref()[e as usize].bits(c0::ACOMODO);
        let declarado = Acomodo::de(b).map_or((0, 0), |a| (a.minimo.0 as i64, a.minimo.1 as i64));
        let dicho = match fila.lugar {
            Lugar::Dentro { ancho, alto, .. } => (ancho.piso(), alto.piso()),
            _ => (0, 0),
        };
        let propio = match Reparto::de(b) {
            Some(r) => {
                let mut ks = [0u8; MAX_HIJOS];
                let n = self.hijos_de(e, &mut ks).min(MAX_HIJOS);
                let mut m = [(0, 0); MAX_HIJOS];
                for (j, &k) in ks[..n].iter().enumerate() {
                    m[j] = self.minimo_de(k);
                }
                let (w, h) = acomodo::minimo(&r, &m[..n]);
                (w, h + self.arriba_de(e))
            }
            None => self.minimo_propio(&fila),
        };
        (propio.0.max(declarado.0).max(dicho.0), propio.1.max(declarado.1).max(dicho.1))
    }

    /// Lo que pide un widget por lo que muestra: su texto con su relleno, el cuadrito de la
    /// casilla, el riel más chico del deslizador. Lo que no se mide así, su tamaño de siempre.
    fn minimo_propio(&self, fila: &Relacion) -> (i64, i64) {
        let [ancho, alto] = def(fila.widget).expect("Relaciones solo acepta widgets del catálogo").tamano;
        let texto = |f: &Fuente| ancho_texto_con(fila.etiqueta, f) as i64;
        match fila.widget {
            widget::BOTON => {
                let icono = if fila.icono > 0 { medida::LADO_ICONO_BOTON + medida::ENTRE_ICONO_BOTON } else { 0 };
                (texto(&Fuente::NEGRITA) + icono + 2 * medida::RELLENO, alto)
            }
            widget::ETIQUETA => {
                let f = match fila.variante {
                    variante::TENUE => Fuente::PEQUENA,
                    variante::NEGRITA | variante::CARTEL => Fuente::NEGRITA,
                    _ => Fuente::NORMAL,
                };
                (texto(&f), alto)
            }
            widget::CASILLA => (medida::LADO_CASILLA + medida::ENTRE_CASILLA + texto(&Fuente::NORMAL), alto.max(medida::LADO_CASILLA)),
            widget::DESLIZADOR if fila.variante == 0 => {
                // Los márgenes, el nombre y el número, más el riel más chico.
                (2 * medida::RIEL_MARGEN + texto_del_riel(fila.etiqueta, fila.max) + medida::RIEL_MINIMO, alto)
            }
            _ => (ancho, alto),
        }
    }

    /// Reparte el espacio de un contenedor que reparte entre lo que lleva adentro: deja el
    /// lugar de cada hijo en `repartido` (se colocan después, en el orden de la tabla).
    fn repartir_hijos(&mut self, e: u8) -> Result<(), ErrorCarga> {
        let r = self.reparto_de(e).expect("solo se llama para los que reparten");
        let fila = *self.rel.fila(e).expect("la fila existe");
        let [px, py, pw, ph] = self.tensores.as_ref()[e as usize].rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        let arriba = self.arriba_de(e);
        let mut ks = [0u8; MAX_HIJOS];
        let n = self.hijos_de(e, &mut ks);
        if n > MAX_HIJOS {
            return Err(ErrorCarga { nombre: fila.etiqueta, tiene: n, entran: MAX_HIJOS, ..ErrorCarga::nuevo(TipoError::DemasiadosHijos, e) });
        }
        let mut hijos = [Acomodo::QUIETO; MAX_HIJOS];
        let mut minimos = [(0, 0); MAX_HIJOS];
        for (j, &k) in ks[..n].iter().enumerate() {
            hijos[j] = self.acomodo_de(k);
            minimos[j] = self.minimo_de(k);
        }
        let mut lugares = [[0i64; 4]; MAX_HIJOS];
        match acomodo::repartir(&r, &hijos[..n], &minimos[..n], [px, py + arriba, pw, (ph - arriba).max(0)], &mut lugares) {
            Ok(()) => {}
            Err(acomodo::NoEntra::Espacio(w, h)) => {
                return Err(ErrorCarga { nombre: fila.etiqueta, tiene: w.max(0) as usize, entran: (h + arriba).max(0) as usize, ..ErrorCarga::nuevo(TipoError::NoEntraReparto, e) });
            }
            Err(acomodo::NoEntra::Hijos) => unreachable!("se revisó arriba"),
        }
        for (j, &k) in ks[..n].iter().enumerate() {
            self.repartido[k as usize] = Some(lugares[j]);
        }
        Ok(())
    }

    /// El rectángulo de un widget que va en un lugar fijo, adentro de un panel o una ventana
    /// (debajo de lo que ya tienen) o en una celda de una grilla.
    fn rect_de_lugar(&mut self, e: u8, fila: &Relacion) -> Result<[Q64; 4], ErrorCarga> {
        let q = Q64::de_entero;
        if let (Lugar::Dentro { .. }, Some(r)) = (fila.lugar, self.repartido[e as usize]) {
            // Adentro de un contenedor que reparte: el lugar que le tocó.
            return Ok(r.map(q));
        }
        let (de, afuera) = match fila.lugar {
            Lugar::Dentro { de, .. } | Lugar::Celda { de, .. } => (de, *self.rel.fila(de).expect("Relaciones lo revisó")),
            Lugar::Lado { de, lado } => {
                // La zona entera de su lado, como la parte el divisor.
                let p = crate::divisor::partes(&self.tensores.as_ref()[de as usize]);
                return Ok(p[if lado == 0 { 0 } else { 2 }].map(Q64::de_entero));
            }
            Lugar::En(r) => {
                if let Some(puesto) = self.puesto[e as usize] {
                    return Ok(puesto);
                }
                // Sin ancho ni alto (`desde(x, y)`): lo que mide lo que muestra (su texto con su
                // relleno; los que no se miden así, su tamaño de siempre).
                if r[2] == Q64::CERO && r[3] == Q64::CERO {
                    let (w, h) = self.minimo_propio(fila);
                    return Ok([r[0], r[1], q(w), q(h)]);
                }
                return Ok(r);
            }
            Lugar::BordeDerecho(_) => unreachable!("la caja del borde se coloca aparte"),
        };
        let [px, py, pw, ph] = self.tensores.as_ref()[de as usize].rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        let se_pasa = |sobra: i64| ErrorCarga { nombre: fila.etiqueta, tiene: sobra as usize, ..ErrorCarga::nuevo(TipoError::NoEntraAdentro, e) };
        match fila.lugar {
            Lugar::Dentro { ancho, alto, .. } if matches!(def(afuera.widget).map(|w| w.contenedor), Some(Contenedor::Fila { .. })) => {
                // En fila: de izquierda a derecha, con `entre` entre uno y otro; a lo alto, todo
                // menos `arriba` arriba y abajo. El título de la barra mide lo que su texto más el
                // relleno.
                let Some(Contenedor::Fila { izquierda, arriba, entre }) = def(afuera.widget).map(|w| w.contenedor) else { unreachable!() };
                // La fila de pestañas: pegadas arriba, y cada una a lo alto de la fila menos
                // la raya de abajo.
                let pestanas = afuera.widget == widget::HERRAMIENTAS && afuera.variante == variante::PESTANA;
                let (arriba, abajo) = if pestanas { (0, 1) } else { (arriba, arriba) };
                let ancho = match ancho.piso() {
                    0 => self.ancho_natural(e, &fila),
                    a => a,
                };
                let alto = if alto == Q64::CERO { ph - arriba - abajo } else { alto.piso() };
                let x = px + izquierda + self.apilado[de as usize];
                let (derecha, abajo) = (x + ancho - (px + pw), arriba + alto - ph);
                if derecha > 0 || abajo > 0 {
                    return Err(se_pasa(derecha.max(abajo)));
                }
                self.apilado[de as usize] += ancho + entre;
                Ok([q(x), q(py + arriba), q(ancho), q(alto)])
            }
            Lugar::Dentro { alto, .. } if matches!(def(afuera.widget).map(|w| w.contenedor), Some(Contenedor::Columna { .. })) => {
                // En columna: uno debajo del otro, a lo ancho de la columna.
                let Some(Contenedor::Columna { arriba, entre }) = def(afuera.widget).map(|w| w.contenedor) else { unreachable!() };
                let alto = if alto == Q64::CERO { self.alto_natural(&fila) } else { alto.piso() };
                let y = py + arriba + self.apilado[de as usize];
                let abajo = y + alto - (py + ph);
                if abajo > 0 {
                    return Err(se_pasa(abajo));
                }
                self.apilado[de as usize] += alto + entre;
                Ok([q(px), q(y), q(pw), q(alto)])
            }
            Lugar::Dentro { ancho, alto, .. } => {
                let arriba = match def(afuera.widget).map(|w| w.contenedor) {
                    Some(Contenedor::Pila { arriba }) => arriba,
                    _ => 0,
                };
                let tamano = def(fila.widget).expect("Relaciones solo acepta widgets del catálogo").tamano;
                let ancho = if ancho == Q64::CERO { tamano[0] } else { ancho.piso() };
                let alto = if alto == Q64::CERO { tamano[1] } else { alto.piso() };
                let y = py + RELLENO + arriba + self.apilado[de as usize];
                let (abajo, derecha) = (y + alto + RELLENO - (py + ph), px + RELLENO + ancho + RELLENO - (px + pw));
                if abajo > 0 || derecha > 0 {
                    return Err(se_pasa(abajo.max(derecha)));
                }
                self.apilado[de as usize] += alto + RELLENO;
                Ok([q(px + RELLENO), q(y), q(ancho), q(alto)])
            }
            Lugar::Celda { fila: f, columna: c, .. } => {
                let (filas, columnas) = (afuera.filas as i64, afuera.columnas as i64);
                let ancho = (pw - RELLENO * (columnas + 1)).max(0) / columnas;
                let alto = (ph - RELLENO * (filas + 1)).max(0) / filas;
                if ancho == 0 || alto == 0 {
                    return Err(se_pasa(RELLENO * (columnas.max(filas) + 1)));
                }
                let (c, f) = (c as i64, f as i64);
                Ok([q(px + c * (ancho + RELLENO) + RELLENO), q(py + f * (alto + RELLENO) + RELLENO), q(ancho), q(alto)])
            }
            _ => unreachable!(),
        }
    }

    /// El lugar de un widget según dónde va. La caja del borde: pegada al borde derecho de su
    /// panel, con el ancho del texto más largo, arriba del panel si entra, y si no, sube hasta
    /// donde haga falta (lo mismo que `rustgraph-interfaz`).
    fn colocar(&mut self, e: u8) -> Result<(), ErrorCarga> {
        let fila = *self.rel.fila(e).expect("la fila existe");
        let q = Q64::de_entero;
        match fila.lugar {
            Lugar::En(_) | Lugar::Dentro { .. } | Lugar::Celda { .. } | Lugar::Lado { .. } => {
                let r = self.rect_de_lugar(e, &fila)?;
                if fila.widget == widget::CONTEXTUAL {
                    return self.colocar_contextual(e, &fila, r);
                }
                let pie = self.pantalla[1].piso();
                let rayas = self.rayas(e);
                let ancho_lista_titulo = if fila.widget == widget::TITULO { self.ancho_lista_titulo(e, &fila) } else { 0 };
                let t = &mut self.tensores.as_mut()[e as usize];
                t.poner_rect(Dir::c0(c0::LUGAR_X), r);
                if fila.widget == widget::VENTANA {
                    // El botón de cerrar es la zona de su capa Contenido: ahí lo busca TOCAR_EN_ZONA.
                    let [x, y, w, _] = r.map(|v| v.piso());
                    let m = (ALTO_CABECERA - medida::CERRAR) / 2;
                    t.poner_rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X), [q(x + w - m - medida::CERRAR), q(y + m), q(medida::CERRAR), q(medida::CERRAR)]);
                }
                if fila.widget == widget::HERRAMIENTA {
                    // La ayuda, debajo del botón: la zona de su capa Contenido.
                    let [x, y, _, h] = r.map(|v| v.piso());
                    let ayuda = if fila.ayuda.is_empty() { fila.etiqueta } else { fila.ayuda };
                    let ancho = ancho_texto_con(ayuda, &Fuente::PEQUENA) as i64 + 2 * medida::RELLENO_AYUDA;
                    t.poner_rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X), [q(x), q(y + h + medida::SEPARACION_AYUDA), q(ancho), q(medida::ALTO_AYUDA)]);
                }
                if fila.widget == widget::DESLIZADOR {
                    // El riel es la zona de su capa Contenido: ahí lo busca DESLIZAR.
                    t.poner_rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X), riel_deslizador(r, fila.etiqueta, fila.min, fila.max, fila.variante));
                }
                if fila.widget == widget::TITULO {
                    // La lista, debajo del título (al pie de la barra): la zona de su capa Contenido.
                    let ancho = ancho_lista_titulo;
                    let [x, y, _, h] = r.map(|v| v.piso());
                    let arriba = y + h + medida::SEPARACION_BARRA;
                    let n = fila.opciones as i64;
                    let alto = n * medida::ALTO_OPCION + 2 * medida::MARGEN + ALTO_RAYA * rayas;
                    if arriba + alto > pie {
                        let entran = ((pie - arriba - 2 * medida::MARGEN - ALTO_RAYA * rayas).max(0) / medida::ALTO_OPCION) as usize;
                        return Err(ErrorCarga { nombre: fila.etiqueta, tiene: n as usize, entran, ..ErrorCarga::nuevo(TipoError::ListaNoEntra, e) });
                    }
                    t.poner_rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X), [q(x), q(arriba), q(ancho), q(alto)]);
                }
                if fila.widget == widget::DESPLEGABLE || fila.widget == widget::MENU {
                    return self.poner_zona_lista(e, &fila);
                }
            }
            Lugar::BordeDerecho(p) => {
                let panel = self.paneles[..self.n_paneles].iter().find(|x| x.0 == p).map(|x| x.1).expect("revisado al unir");
                let [px, py, pw, ph] = panel.map(|v| v.piso());
                let (derecha, pie) = (px + pw, py + ph);
                let mut ancho = 0;
                let mut cuantas = 0;
                for (k, o) in self.rel.opciones_de(e).enumerate() {
                    // El más ancho de sus dos textos (el suyo y el que va en su lugar).
                    let mut a = self.ancho_opcion(fila.primera as usize + k, o).max(ancho_texto_con(o.en_lugar.texto, &Fuente::NORMAL) as i64);
                    let atajo = match self.op_atajo_de[fila.primera as usize + k] {
                        NINGUNO if o.atajo.is_empty() => 0,
                        NINGUNO => ancho_texto_con(o.atajo, &Fuente::PEQUENA) as i64,
                        i => self.ancho_texto[i as usize],
                    };
                    if atajo > 0 {
                        a += atajo + medida::ENTRE_ATAJO;
                    }
                    ancho = ancho.max(a);
                    cuantas += 1;
                }
                let ancho = ancho + 2 * medida::RELLENO + 2 * medida::MARGEN;
                let alto = cuantas * medida::ALTO_OPCION + 2 * medida::MARGEN + ALTO_RAYA * self.rayas(e);
                let x = derecha - medida::SEPARACION - ancho;
                let y = (pie - medida::SEPARACION - alto).min(py + medida::SEPARACION);
                // Tiene que entrar en la pantalla: arriba, hasta el borde de arriba.
                let alto_pantalla = self.pantalla[1].piso();
                if y < 0 || y + alto > alto_pantalla {
                    let lugar = (pie - medida::SEPARACION).min(alto_pantalla) - 2 * medida::MARGEN;
                    let entran = (lugar.max(0) / medida::ALTO_OPCION) as usize;
                    return Err(ErrorCarga { nombre: p, tiene: cuantas as usize, entran, ..ErrorCarga::nuevo(TipoError::NoEntra, e) });
                }
                if x < 0 {
                    return Err(ErrorCarga { nombre: p, ..ErrorCarga::nuevo(TipoError::MuyAncha, e) });
                }
                let t = &mut self.tensores.as_mut()[e as usize];
                t.poner_rect(Dir::c0(c0::LUGAR_X), [q(x), q(y), q(ancho), q(alto)]);
                t.poner_rect(Dir::c0(c0::LLAMADA_X), [q(derecha - medida::FRANJA), q(py), q(medida::FRANJA), q(ph)]);
            }
        }
        Ok(())
    }

    /// La lista de la desplegable y del menú, debajo de la cabeza: la zona de su capa
    /// Contenido. Con las opciones de la tabla tienen que entrar todas hasta el pie de la
    /// pantalla; con las de la app (la desplegable sin opciones en la tabla) la lista mide las
    /// que entran y se corre (tiene que entrar al menos una).
    fn poner_zona_lista(&mut self, e: u8, fila: &Relacion) -> Result<(), ErrorCarga> {
        let q = Q64::de_entero;
        let pie = self.pantalla[1].piso();
        let rayas = self.rayas(e);
        let de_la_app = fila.widget == widget::DESPLEGABLE && fila.opciones == 0;
        let minimo = if fila.widget == widget::MENU { medida::ANCHO_LISTA_MENU } else { medida::ANCHO_LISTA_DESPLEGABLE };
        let t = &mut self.tensores.as_mut()[e as usize];
        let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        let arriba = y + h + medida::SEPARACION_LISTA;
        let entran = (pie - arriba - 2 * medida::MARGEN - ALTO_RAYA * rayas).max(0) / medida::ALTO_OPCION;
        let n = if de_la_app { t.entero(c0::RENGLONES).max(0) } else { fila.opciones as i64 };
        let filas = if de_la_app { n.min(entran) } else { n };
        let no_entra = if de_la_app { n > 0 && entran < 1 } else { n > entran };
        if no_entra {
            return Err(ErrorCarga { nombre: fila.etiqueta, tiene: n as usize, entran: entran as usize, ..ErrorCarga::nuevo(TipoError::ListaNoEntra, e) });
        }
        let alto = filas * medida::ALTO_OPCION + 2 * medida::MARGEN + ALTO_RAYA * rayas;
        t.poner_rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X), [q(x), q(arriba), q(w.max(minimo)), q(alto)]);
        // Que no quede corrida de más (la lista pudo crecer o achicarse).
        let k = t.entero(c0::ELEGIDO);
        crate::funciones::traer_a_la_lista(t, k);
        Ok(())
    }

    /// El ancho del texto de la opción `j` (la fila de opciones de la tabla), en la letra normal:
    /// el de la app si lo da (`texto_de`), si no el suyo.
    fn ancho_opcion(&self, j: usize, o: &Opcion) -> i64 {
        match self.op_texto_de[j] {
            NINGUNO => ancho_texto_con(o.texto, &Fuente::NORMAL) as i64,
            i => self.ancho_texto_normal[i as usize],
        }
    }

    /// El ancho de la lista de un título de la barra: el texto más ancho con su atajo (en la
    /// fuente chica, con tres rellenos antes), dos rellenos y 8; al menos 180.
    fn ancho_lista_titulo(&self, e: u8, fila: &Relacion) -> i64 {
        let mut ancho = 0;
        for (k, o) in self.rel.opciones_de(e).enumerate() {
            let atajo = match self.op_atajo_de[fila.primera as usize + k] {
                NINGUNO if o.atajo.is_empty() => 0,
                NINGUNO => ancho_texto_con(o.atajo, &Fuente::PEQUENA) as i64,
                i => self.ancho_texto[i as usize],
            };
            let atajo = if atajo > 0 { atajo + 3 * medida::RELLENO } else { 0 };
            ancho = ancho.max(self.ancho_opcion(fila.primera as usize + k, o) + atajo);
        }
        (ancho + 2 * medida::RELLENO + 8).max(medida::ANCHO_LISTA_BARRA)
    }

    /// Cuántas de las opciones de `e` llevan una raya arriba.
    fn rayas(&self, e: u8) -> i64 {
        self.rel.opciones_de(e).filter(|o| o.raya).count() as i64
    }

    /// El menú contextual: `zona` es donde lo llama el clic derecho. Su tamaño sale de sus
    /// opciones (el texto más ancho, el atajo más ancho, los rellenos, el lugar de los dibujos y
    /// el título; las órdenes y las rayas a lo alto) y tiene que entrar en la zona. Con órdenes
    /// que se esconden mide las que se ven ahora (`VISIBLES`): a lo ancho tienen que entrar
    /// todas, y a lo alto las que no se esconden; si las que se ven no entran a lo alto, no
    /// aparece (y la vuelta lo dice en `Salida::no_entra`). Escondido, espera en la esquina de la
    /// zona; a la vista, queda donde está (sin salirse).
    fn colocar_contextual(&mut self, e: u8, fila: &Relacion, zona: [Q64; 4]) -> Result<(), ErrorCarga> {
        let q = Q64::de_entero;
        let [zx, zy, zw, zh] = zona.map(|v| v.piso());
        let con_ver = self.con_ver[e as usize];
        let siempre = if con_ver { self.siempre_visibles(fila) } else { todas(fila.opciones as usize) };
        let (ancho, _, _, _) = self.medir_contextual(e, fila, todas(fila.opciones as usize));
        let (_, alto, cuantas, rayas) = self.medir_contextual(e, fila, siempre);
        if alto > zh {
            let arriba = alto - cuantas * medida::ALTO_CONTEXTUAL - ALTO_RAYA * rayas.count_ones() as i64;
            let entran = ((zh - arriba).max(0) / medida::ALTO_CONTEXTUAL) as usize;
            return Err(ErrorCarga { nombre: fila.etiqueta, tiene: cuantas as usize, entran, ..ErrorCarga::nuevo(TipoError::NoEntra, e) });
        }
        if ancho > zw {
            return Err(ErrorCarga { nombre: fila.etiqueta, ..ErrorCarga::nuevo(TipoError::MuyAncha, e) });
        }
        let visibles = self.tensores.as_ref()[e as usize].bits(c0::VISIBLES);
        let (ancho, alto, cuantas, rayas) = self.medir_contextual(e, fila, visibles);
        let cabe = alto <= zh;
        if cabe {
            self.no_entra &= !(1 << e);
        } else {
            self.no_entra |= 1 << e;
        }
        let arriba = if self.titulo_de[e as usize] == NINGUNO { 0 } else { medida::TITULO_CONTEXTUAL };
        let izquierda = if fila.iconos { medida::ICONO_CONTEXTUAL } else { 0 };
        let t = &mut self.tensores.as_mut()[e as usize];
        if con_ver {
            // Sus renglones son las que se ven, juntas (ninguno si no entran).
            t.poner_entero(c0::RENGLONES, if cabe { cuantas } else { 0 });
            t.poner_bits(c0::RAYAS, rayas);
        }
        let alto = alto.min(zh);
        let [x, y, _, _] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        let (x, y) = if t.visible() { (x.min(zx + zw - ancho).max(zx), y.min(zy + zh - alto).max(zy)) } else { (zx, zy) };
        t.poner_rect(Dir::c0(c0::LLAMADA_X), zona);
        t.poner_rect(Dir::c0(c0::LUGAR_X), [q(x), q(y), q(ancho), q(alto)]);
        t.poner_entero(c0::ARRIBA, arriba);
        t.poner_entero(c0::IZQUIERDA, izquierda);
        Ok(())
    }

    /// Las opciones del menú contextual `e` que no se esconden nunca (sin `ver`).
    fn siempre_visibles(&self, fila: &Relacion) -> u128 {
        let mut m = 0;
        for k in 0..fila.opciones as usize {
            if self.op_ver[fila.primera as usize + k] == NINGUNO {
                m |= 1 << k;
            }
        }
        m
    }

    /// El ancho y el alto del menú contextual `e` con las opciones de `mascara` a la vista (bit
    /// k = su opción k), cuántas son y sus rayas (bit n = el renglón n que se ve). Cada raya va
    /// con su orden: la de una escondida no se ve; con órdenes que se esconden, arriba de todo
    /// no va ninguna (sin esconder, como siempre).
    fn medir_contextual(&self, e: u8, fila: &Relacion, mascara: u128) -> (i64, i64, i64, u128) {
        let (mut texto, mut atajo, mut cuantas, mut rayas) = (0, 0, 0, 0u128);
        for (k, o) in self.rel.opciones_de(e).enumerate() {
            if mascara & (1 << k) == 0 {
                continue;
            }
            texto = texto.max(self.ancho_opcion(fila.primera as usize + k, o)).max(ancho_texto_con(o.en_lugar.texto, &Fuente::NORMAL) as i64);
            let a = match self.op_atajo_de[fila.primera as usize + k] {
                NINGUNO => ancho_texto_con(o.atajo, &Fuente::NORMAL) as i64,
                i => self.ancho_texto_normal[i as usize],
            };
            atajo = atajo.max(a);
            if o.raya && (cuantas > 0 || !self.con_ver[e as usize]) {
                rayas |= 1 << cuantas;
            }
            cuantas += 1;
        }
        let izquierda = if fila.iconos { medida::ICONO_CONTEXTUAL } else { 0 };
        let mut ancho = texto + atajo + izquierda + 3 * medida::RELLENO_CONTEXTUAL + medida::EXTRA_CONTEXTUAL;
        let mut alto = cuantas * medida::ALTO_CONTEXTUAL + ALTO_RAYA * rayas.count_ones() as i64 + 2 * medida::MARGEN_CONTEXTUAL;
        if let Some(&w) = self.ancho_texto_negrita.get(self.titulo_de[e as usize] as usize) {
            ancho = ancho.max(w + 2 * medida::RELLENO_CONTEXTUAL);
            alto += medida::TITULO_CONTEXTUAL;
        }
        (ancho, alto, cuantas, rayas)
    }

    /// Las órdenes del menú contextual `e` que se ven con estas condiciones: si cambiaron, sus
    /// renglones pasan a ser esas y el menú se mide de nuevo. Lo marcado se olvida.
    fn ver_contextual(&mut self, e: u8, condiciones: u128) {
        let Some(fila) = self.rel.fila(e).copied() else { return };
        let cumple = |c: u16| c == NINGUNO || condiciones & (1 << c) != 0;
        let mut vis = 0u128;
        for k in 0..fila.opciones as usize {
            if cumple(self.op_ver[fila.primera as usize + k]) {
                vis |= 1 << k;
            }
        }
        let t = &mut self.tensores.as_mut()[e as usize];
        if t.bits(c0::VISIBLES) == vis {
            return;
        }
        t.poner_bits(c0::VISIBLES, vis);
        t.poner_entero(c0::MARCADO, tensor::NINGUNO);
        let zona = t.rect(Dir::c0(c0::LLAMADA_X));
        // Ya entró al cargar con las que no se esconden: esto no falla.
        let _ = self.colocar_contextual(e, &fila, zona);
    }

    /// ¿La desplegable `e` toma sus opciones de la app? (No tiene opciones en la tabla: cuántas
    /// las pone `poner_cuantos` y sus textos los da la app al dibujar; desde la versión 20.)
    pub fn opciones_de_la_app(&self, e: u8) -> bool {
        self.rel.fila(e).is_some_and(|f| f.widget == widget::DESPLEGABLE && f.opciones == 0)
    }

    /// La opción (en el orden de la tabla) que muestra el renglón `k` de `e`: la misma, salvo
    /// en el menú contextual con órdenes que se esconden (la k-ésima que se ve).
    pub fn opcion_de(&self, e: u8, k: usize) -> Option<usize> {
        let fila = self.rel.fila(e)?;
        if !self.con_ver[e as usize] {
            return (k < fila.opciones as usize).then_some(k);
        }
        let vis = self.tensor(e)?.bits(c0::VISIBLES);
        u32::try_from(k).ok().and_then(|k| nesima(vis, k)).map(|k| k as usize)
    }

    /// El título del menú contextual `e`: el valor de su texto de la app (en `textos`, los
    /// valores en el orden de `Aplicacion::textos`). `None` si no lleva título.
    pub fn titulo<'t>(&self, e: u8, textos: &[&'t str]) -> Option<&'t str> {
        match self.titulo_de.get(e as usize).copied() {
            Some(NINGUNO) | None => None,
            Some(i) => Some(textos.get(i as usize).copied().unwrap_or("")),
        }
    }

    /// Un panel cambió de lugar o de tamaño: se vuelven a colocar sus cajas. Si ya no entran,
    /// lo dice (y quedan donde estaban).
    pub fn poner_panel(&mut self, nombre: &str, r: [Q64; 4]) -> Result<(), ErrorCarga> {
        let Some(i) = self.paneles[..self.n_paneles].iter().position(|p| p.0 == nombre) else {
            return Err(ErrorCarga::nuevo(TipoError::SinPanel, 0));
        };
        let antes = self.paneles[i].1;
        self.paneles[i].1 = r;
        for e in 0..self.n {
            if matches!(self.rel.fila(e as u8).map(|f| f.lugar), Some(Lugar::BordeDerecho(p)) if p == nombre) {
                if let Err(err) = self.colocar(e as u8) {
                    self.paneles[i].1 = antes;
                    for k in 0..=e {
                        let _ = self.colocar(k as u8);
                    }
                    return Err(err);
                }
            }
        }
        Ok(())
    }

    /// La pantalla cambió de tamaño (o la app quiere que lo suyo no pase de un lugar: una
    /// ventana que es la pantalla de su tabla). Lo que se coloque desde ahora (`poner_lugar`,
    /// `poner_cuantos`) se mide con esta: las listas llegan hasta su pie. Lo ya colocado queda.
    pub fn poner_pantalla(&mut self, pantalla: [Q64; 2]) {
        self.pantalla = pantalla;
    }

    /// Un widget de lugar fijo (`Lugar::En`) pasa a `r`: la app acomoda sus widgets a la pantalla
    /// o a un panel que cambió de tamaño. Se vuelven a colocar todos (lo de adentro sigue a lo de
    /// afuera). Si el widget no es de lugar fijo, o algo ya no entra, lo dice y queda todo como
    /// estaba.
    pub fn poner_lugar(&mut self, e: u8, r: [Q64; 4]) -> Result<(), ErrorCarga> {
        let Some(fila) = self.rel.fila(e).copied() else {
            return Err(ErrorCarga::nuevo(TipoError::NoEsFijo, e));
        };
        if !matches!(fila.lugar, Lugar::En(_)) {
            return Err(ErrorCarga { nombre: fila.etiqueta, ..ErrorCarga::nuevo(TipoError::NoEsFijo, e) });
        }
        let antes = self.puesto[e as usize];
        if antes == Some(r) {
            return Ok(());
        }
        self.puesto[e as usize] = Some(r);
        if let Err(err) = self.colocar_todos() {
            self.puesto[e as usize] = antes;
            let _ = self.colocar_todos();
            return Err(err);
        }
        Ok(())
    }

    /// Los valores de los textos de la app (en el orden de `Aplicacion::textos`) cambiaron: se
    /// vuelven a colocar las cajas (su ancho depende de ellos). Si una ya no entra, lo dice.
    pub fn poner_textos(&mut self, valores: &[&str]) -> Result<(), ErrorCarga> {
        let mut cambio = false;
        for (i, v) in valores.iter().take(MAX_TEXTOS).enumerate() {
            let a = ancho_texto_con(v, &Fuente::PEQUENA) as i64;
            let b = ancho_texto_con(v, &Fuente::NORMAL) as i64;
            let c = ancho_texto_con(v, &Fuente::NEGRITA) as i64;
            cambio |= self.ancho_texto[i] != a || self.ancho_texto_normal[i] != b || self.ancho_texto_negrita[i] != c;
            self.ancho_texto[i] = a;
            self.ancho_texto_normal[i] = b;
            self.ancho_texto_negrita[i] = c;
        }
        if cambio {
            self.colocar_todos()?;
        }
        Ok(())
    }

    /// Los renglones de la app de la entidad `e` (los títulos de las pestañas): mide cada uno y
    /// deja su ancho en el tensor; `marcas`: bit n = el renglón n tiene cambios sin guardar;
    /// `elegido`: el que va elegido. Las pestañas se corren para que el elegido se vea. Si son
    /// demasiados, o el widget no lleva renglones, lo dice (y no cambia nada).
    pub fn poner_renglones(&mut self, e: u8, textos: &[&str], marcas: u128, elegido: Option<usize>) -> Result<(), ErrorCarga> {
        let fila = *self.rel.fila(e).ok_or(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e))?;
        if fila.widget != widget::PESTANAS {
            return Err(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e));
        }
        if textos.len() > pestanas::MAX_PESTANAS {
            return Err(ErrorCarga { nombre: fila.etiqueta, tiene: textos.len(), entran: pestanas::MAX_PESTANAS, ..ErrorCarga::nuevo(TipoError::DemasiadosRenglones, e) });
        }
        let t = &mut self.tensores.as_mut()[e as usize];
        for (k, x) in textos.iter().enumerate() {
            pestanas::poner_ancho(t, k, pestanas::ancho_de(ancho_texto_con(x, &Fuente::NORMAL) as i64));
        }
        let n = textos.len() as i64;
        t.poner_entero(c0::RENGLONES, n);
        let solo = if n >= 128 { u128::MAX } else { (1u128 << n) - 1 };
        pestanas::poner_bits_cn(t, cn::MARCAS, marcas & solo);
        let elegido = elegido.filter(|&k| (k as i64) < n).map_or(tensor::NINGUNO, |k| k as i64);
        t.poner_entero(c0::ELEGIDO, elegido);
        if t.entero(c0::MARCADO) >= n {
            t.poner_entero(c0::MARCADO, tensor::NINGUNO);
        }
        let desde = pestanas::entero(t, cn::DESDE).min((n - 1).max(0));
        pestanas::poner(t, cn::DESDE, desde);
        pestanas::traer(t);
        Ok(())
    }

    /// Cuántas filas tiene la lista `e` (las da la app: sus textos van al dibujar) y cuál va
    /// elegida. Si la elegida ya no está, queda la última. Si el widget no es una lista, lo dice
    /// (y no cambia nada).
    pub fn poner_cuantos(&mut self, e: u8, n: usize, elegido: Option<usize>) -> Result<(), ErrorCarga> {
        let fila = *self.rel.fila(e).ok_or(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e))?;
        if fila.widget == widget::DESPLEGABLE && fila.opciones == 0 {
            return self.poner_opciones(e, &fila, n, elegido);
        }
        if fila.widget != widget::LISTA {
            return Err(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e));
        }
        let t = &mut self.tensores.as_mut()[e as usize];
        let n = n.min(i64::MAX as usize) as i64;
        t.poner_entero(c0::RENGLONES, n);
        let el = match elegido {
            Some(k) if (k as i64) < n => k as i64,
            Some(_) => n - 1,
            None => tensor::NINGUNO,
        };
        t.poner_entero(c0::ELEGIDO, el);
        if t.entero(c0::MARCADO) >= n {
            t.poner_entero(c0::MARCADO, tensor::NINGUNO);
        }
        crate::lista::ajustar(t);
        Ok(())
    }

    /// Las opciones de la desplegable que las toma de la app: cuántas son (hasta
    /// [`tensor::MAX_RENGLONES`]), todas habilitadas, y cuál va elegida (es su valor; sin
    /// elegida, la primera). Rearma su lista: mide las que entran hasta el pie.
    fn poner_opciones(&mut self, e: u8, fila: &Relacion, n: usize, elegido: Option<usize>) -> Result<(), ErrorCarga> {
        if n > tensor::MAX_RENGLONES as usize {
            return Err(ErrorCarga { nombre: fila.etiqueta, tiene: n, entran: tensor::MAX_RENGLONES as usize, ..ErrorCarga::nuevo(TipoError::DemasiadosRenglones, e) });
        }
        let t = &mut self.tensores.as_mut()[e as usize];
        let n = n as i64;
        let el = elegido.map_or(0, |k| (k as i64).min(n - 1)).max(0);
        assert!(t.poner_rango(Q64::CERO, Q64::de_entero((n - 1).max(0)), Q64::de_entero(el)), "el rango va de 0 a la última");
        t.poner_entero(c0::RENGLONES, n);
        t.poner_entero(c0::ELEGIDO, el);
        t.poner_bits(c0::HABILITADOS, if n >= 128 { u128::MAX } else { (1u128 << n) - 1 });
        if t.entero(c0::MARCADO) >= n {
            t.poner_entero(c0::MARCADO, tensor::NINGUNO);
        }
        self.poner_zona_lista(e, fila)
    }

    /// El alto de cada fila de la lista o el árbol `e`, en píxeles (al cargar es
    /// [`crate::lista::ALTO_FILA`]). Con el alto de dos renglones, el árbol escribe la nota
    /// debajo del texto (los proyectos recientes: el nombre y la ruta). Dice si el widget no es
    /// una lista ni un árbol, o si el alto no está entre 1 y 255.
    pub fn poner_alto_fila(&mut self, e: u8, alto: u32) -> Result<(), ErrorCarga> {
        let fila = *self.rel.fila(e).ok_or(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e))?;
        if fila.widget != widget::LISTA && fila.widget != widget::ARBOL {
            return Err(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e));
        }
        if !(1..=255).contains(&alto) {
            return Err(ErrorCarga { nombre: fila.etiqueta, tiene: alto as usize, entran: 255, ..ErrorCarga::nuevo(TipoError::DemasiadosRenglones, e) });
        }
        let t = &mut self.tensores.as_mut()[e as usize];
        assert!(t.escribir(Dir::c0(c0::ALTO_RENGLON), Q64::de_entero(alto as i64)));
        crate::lista::no_correr_de_mas(t, &Entrada::en(0, 0, Suceso::Nada));
        Ok(())
    }

    /// Las filas que se ven del árbol `e` (las de sus carpetas abiertas, en orden: las da la
    /// app, que es la dueña de los nodos) y cuál va elegida. Se llama al empezar y cada vez que
    /// la app cambia algo (abrió o cerró una carpeta: aviso «alternar»; movió un nodo). Si la
    /// elegida ya no está, queda la última. Dice si el widget no es un árbol, si son más de
    /// [`crate::arbol::MAX_FILAS`] o si alguna está más honda que [`crate::arbol::MAX_NIVEL`]
    /// (y no cambia nada).
    pub fn poner_filas(&mut self, e: u8, filas: &[crate::arbol::FilaArbol], elegido: Option<usize>) -> Result<(), ErrorCarga> {
        use crate::arbol;
        let fila = *self.rel.fila(e).ok_or(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e))?;
        if fila.widget != widget::ARBOL {
            return Err(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e));
        }
        if filas.len() > arbol::MAX_FILAS {
            return Err(ErrorCarga { nombre: fila.etiqueta, tiene: filas.len(), entran: arbol::MAX_FILAS, ..ErrorCarga::nuevo(TipoError::DemasiadosRenglones, e) });
        }
        if let Some(f) = filas.iter().find(|f| f.nivel > arbol::MAX_NIVEL) {
            return Err(ErrorCarga { nombre: fila.etiqueta, tiene: f.nivel as usize, entran: arbol::MAX_NIVEL as usize, ..ErrorCarga::nuevo(TipoError::NivelDeMas, e) });
        }
        let t = &mut self.tensores.as_mut()[e as usize];
        let n = filas.len() as i64;
        t.poner_entero(c0::RENGLONES, n);
        for (k, f) in filas.iter().enumerate() {
            arbol::poner_fila(t, k, *f);
        }
        let el = match elegido {
            Some(k) if (k as i64) < n => k as i64,
            Some(_) => n - 1,
            None => tensor::NINGUNO,
        };
        t.poner_entero(c0::ELEGIDO, el);
        // Las filas cambiaron debajo del puntero: no correr de más y volver a marcar.
        crate::lista::no_correr_de_mas(t, &Entrada::en(0, 0, Suceso::Nada));
        Ok(())
    }

    /// Abre el diálogo `e` con este texto (lo vuelve a dar al dibujar): parte el texto en
    /// renglones, pone la caja en el medio de su lugar, marca el primer botón y lo muestra.
    /// Dice si el widget no es un diálogo o si el texto no entra (más de 512 bytes o de 10
    /// renglones de 52 letras), y no abre nada. Al que pide un texto lo abre con el campo vacío
    /// (con algo escrito: [`Director::pedir_texto`]).
    pub fn abrir_dialogo(&mut self, e: u8, texto: &str) -> Result<(), ErrorCarga> {
        match self.widget(e) {
            Some(widget::PEDIR) => self.pedir_texto(e, texto, ""),
            _ => self.abrir_solo(e, texto, false),
        }
    }

    /// Abre el diálogo que pide un texto `e` con este texto y `inicial` escrito en su campo, todo
    /// seleccionado (escribir lo reemplaza). Dice si el widget no es un diálogo que pide un texto,
    /// si el texto no entra (como [`Director::abrir_dialogo`]) o si `inicial` no entra en el
    /// campo (`TextoDeMas`, `CaracterNoVa`), y no abre nada. Lo escrito: [`Director::campo`].
    pub fn pedir_texto(&mut self, e: u8, texto: &str, inicial: &str) -> Result<(), ErrorCarga> {
        if self.widget(e) != Some(widget::PEDIR) {
            return Err(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e));
        }
        let mut c = rustgraph_entrada_texto::Campo::nuevo();
        self.con_texto(e, &mut c, inicial)?;
        c.seleccionar_todo();
        self.abrir_solo(e, texto, true)?;
        let t = &mut self.tensores.as_mut()[e as usize];
        crate::campo::guardar(t, &c);
        let mut c = crate::pedir::campo_de(t);
        c.ajustar(crate::dialogo::campo(t));
        crate::campo::guardar(t, &c);
        t.poner_entero_cn(cn::APRETADA, 0);
        Ok(())
    }

    /// Pone `texto` en el campo `c` del widget `e`, o dice por qué no entra.
    fn con_texto(&self, e: u8, c: &mut rustgraph_entrada_texto::Campo, texto: &str) -> Result<(), ErrorCarga> {
        let nombre = self.rel.fila(e).map_or("", |f| f.etiqueta);
        match c.con_texto(texto) {
            Ok(_) => Ok(()),
            Err(rustgraph_entrada_texto::NoCabe::Largo { tiene }) => Err(ErrorCarga { nombre, tiene, entran: crate::campo::MAX_TEXTO, ..ErrorCarga::nuevo(TipoError::TextoDeMas, e) }),
            Err(rustgraph_entrada_texto::NoCabe::Caracter { posicion }) => Err(ErrorCarga { nombre, tiene: posicion, ..ErrorCarga::nuevo(TipoError::CaracterNoVa, e) }),
        }
    }

    /// Revisa el texto de un diálogo y lo abre (con un campo, si `con_campo`).
    fn abrir_solo(&mut self, e: u8, texto: &str, con_campo: bool) -> Result<(), ErrorCarga> {
        use crate::dialogo as dl;
        let fila = *self.rel.fila(e).ok_or(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e))?;
        if !es_dialogo(fila.widget) {
            return Err(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e));
        }
        if texto.len() > dl::MAX_TEXTO {
            return Err(ErrorCarga { nombre: fila.etiqueta, tiene: texto.len(), entran: dl::MAX_TEXTO, ..ErrorCarga::nuevo(TipoError::TextoDeMas, e) });
        }
        let lineas = dl::partir(texto, |_, _| ());
        if lineas > dl::RENGLONES {
            return Err(ErrorCarga { nombre: fila.etiqueta, tiene: lineas, entran: dl::RENGLONES, ..ErrorCarga::nuevo(TipoError::TextoDeMas, e) });
        }
        dl::abrir(&mut self.tensores.as_mut()[e as usize], lineas as i64, con_campo);
        Ok(())
    }

    /// Pone el texto del campo `e` (el cursor queda al final, sin selección). Dice si el widget
    /// no es un campo, si el texto pasa de 256 bytes o si lleva una letra que no va (de control,
    /// o un salto en un campo de un renglón; el UTF-8 sí va), y no cambia nada.
    pub fn poner_texto(&mut self, e: u8, texto: &str) -> Result<(), ErrorCarga> {
        if self.widget(e) == Some(widget::LINEA) {
            // Con acentos y eñes: si no entra, no cambia nada.
            let mut c = self.linea(e).expect("es un campo de una línea");
            if texto.len() > crate::linea::MAX_TEXTO {
                let nombre = self.rel.fila(e).map_or("", |f| f.etiqueta);
                return Err(ErrorCarga { nombre, tiene: texto.len(), entran: crate::linea::MAX_TEXTO, ..ErrorCarga::nuevo(TipoError::TextoDeMas, e) });
            }
            assert!(c.fijar(texto), "entra: se revisó el largo");
            return self.poner_linea(e, &c);
        }
        if self.widget(e) != Some(widget::CAMPO) {
            return Err(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e));
        }
        let mut c = self.campo(e).expect("es un campo");
        self.con_texto(e, &mut c, texto)?;
        self.poner_campo(e, &c)
    }

    /// Pone el campo `e` entero (el texto, el cursor, la selección, el modo: con
    /// `Campo::poner_contrasena`, `Campo::poner_multilinea`). El foco no: es del estado.
    pub fn poner_campo(&mut self, e: u8, c: &rustgraph_entrada_texto::Campo) -> Result<(), ErrorCarga> {
        if self.widget(e) != Some(widget::CAMPO) {
            return Err(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e));
        }
        let t = &mut self.tensores.as_mut()[e as usize];
        crate::campo::guardar(t, c);
        let mut c = crate::campo::campo(t);
        c.ajustar(crate::campo::lugar(t));
        crate::campo::guardar(t, &c);
        Ok(())
    }

    /// Pone el campo de una línea `e` entero (el texto, el cursor, si se ve oculto, si acepta la
    /// «/»). El foco no: es del estado.
    pub fn poner_linea(&mut self, e: u8, c: &rustgraph_entrada_texto::linea::CampoLinea) -> Result<(), ErrorCarga> {
        if self.widget(e) != Some(widget::LINEA) {
            return Err(ErrorCarga::nuevo(TipoError::NoLlevaRenglones, e));
        }
        crate::linea::guardar(&mut self.tensores.as_mut()[e as usize], c);
        Ok(())
    }

    /// El campo de una línea `e`, leído del tensor (su texto: `.texto()`). `None` si no es uno.
    pub fn linea(&self, e: u8) -> Option<rustgraph_entrada_texto::linea::CampoLinea> {
        (self.widget(e) == Some(widget::LINEA)).then(|| crate::linea::linea(self.tensor(e).expect("la entidad existe")))
    }

    /// El campo `e`, leído del tensor (su texto: `.texto()`); también el de un diálogo que pide
    /// un texto (lo escrito). `None` si no es ninguno de los dos.
    pub fn campo(&self, e: u8) -> Option<rustgraph_entrada_texto::Campo> {
        match self.widget(e) {
            Some(widget::CAMPO) => Some(crate::campo::campo(self.tensor(e).expect("la entidad existe"))),
            Some(widget::PEDIR) => Some(crate::pedir::campo_de(self.tensor(e).expect("la entidad existe"))),
            _ => None,
        }
    }

    /// Las tres partes del divisor `e` (la primera zona, la raya y la segunda, en píxeles), para
    /// acomodar lo de cada lado. `None` si no es un divisor.
    pub fn partir_divisor(&self, e: u8) -> Option<[[i64; 4]; 3]> {
        (self.widget(e) == Some(widget::DIVISOR)).then(|| crate::divisor::partes(self.tensor(e).expect("la entidad existe")))
    }

    /// Mueve, gira o agranda la entidad `e`: cuánto se corre su centro (en píxeles), el giro
    /// (un cuaternión; en la pantalla, alrededor del eje que sale de ella) y la escala. Cambia
    /// solo su capa 0: el dibujo no se repite (lo gira y lo estira el compositor) y lo de
    /// alrededor no se entera. El ratón la toca donde se la ve. `false` si no existe o si la
    /// escala no es mayor que cero.
    pub fn transformar(&mut self, e: u8, corrimiento: (Q64, Q64), giro: motor::q64::Cuaternion, escala: Q64) -> bool {
        if (e as usize) >= self.n || escala <= Q64::CERO {
            return false;
        }
        crate::transformacion::poner(&mut self.tensores.as_mut()[e as usize], corrimiento, giro.normalizado(), escala);
        true
    }

    /// ¿Tiene el foco la entidad `e`? (La app se lo dice al contenido de una vista:
    /// `editor.poner_foco(d.tiene_foco(e))`.)
    pub fn tiene_foco(&self, e: u8) -> bool {
        self.tensor(e).is_some_and(|t| t.bits(c0::ESTADO) & tensor::estado::FOCO != 0)
    }

    /// El lugar de la entidad `e`, en píxeles ([x, y, ancho, alto]): donde la app dibuja el
    /// contenido de una vista y el área que le da a su `procesar`.
    pub fn lugar(&self, e: u8) -> Option<[i64; 4]> {
        self.tensor(e).map(|t| t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso()))
    }

    /// ¿Está abierto el diálogo `e` (también el que pide un texto y el de archivos)?
    pub fn dialogo_abierto(&self, e: u8) -> bool {
        self.widget(e).is_some_and(|w| es_dialogo(w) || w == widget::ARCHIVOS) && self.tensor(e).is_some_and(|t| t.visible())
    }

    /// Cierra el diálogo `e` sin elegir nada y sin avisar (la app lo cierra por su cuenta: al
    /// salir, o cuando lo que preguntaba ya no hace falta). `false` si no es un diálogo o si ya
    /// estaba cerrado.
    #[must_use = "devuelve false si no es un diálogo o si ya estaba cerrado"]
    pub fn cerrar_dialogo(&mut self, e: u8) -> bool {
        if !self.widget(e).is_some_and(es_dialogo) || !self.dialogo_abierto(e) {
            return false;
        }
        self.tensores.as_mut()[e as usize].con_bits(c0::ACTIVAS, VIVO, false);
        true
    }

    /// Abre o cierra el diálogo de archivos `e` (lo que muestra lo prepara la app en su módulo:
    /// `abrir_en`). `false` si no es un diálogo de archivos.
    #[must_use = "devuelve false si no es un diálogo de archivos"]
    pub fn abrir_archivos(&mut self, e: u8, si: bool) -> bool {
        if self.widget(e) != Some(widget::ARCHIVOS) {
            return false;
        }
        self.tensores.as_mut()[e as usize].con_bits(c0::ACTIVAS, VIVO, si);
        true
    }

    /// Dónde soltaron lo que se arrastró afuera (aviso «afuera»), o dónde quedó el puntero.
    pub fn soltado_en(&self, e: u8) -> Option<(i64, i64)> {
        let t = self.tensor(e)?;
        Some((t.entero_cn(cn::PUNTERO_X), t.entero_cn(cn::PUNTERO_Y)))
    }

    /// El renglón elegido de una entidad (la pestaña elegida), si hay.
    pub fn elegido(&self, e: u8) -> Option<usize> {
        let k = self.tensor(e)?.entero(c0::ELEGIDO);
        (k >= 0).then_some(k as usize)
    }

    /// El renglón del último aviso propio de una entidad: la pestaña que pidieron cerrar, la
    /// del menú, adónde se movió.
    pub fn pedido(&self, e: u8) -> Option<usize> {
        let k = pestanas::entero(self.tensor(e)?, cn::PEDIDO);
        (k >= 0).then_some(k as usize)
    }

    /// De dónde se movió el renglón del último «movido» (la pestaña arrastrada).
    pub fn movido_de(&self, e: u8) -> Option<usize> {
        let k = pestanas::entero(self.tensor(e)?, cn::DE);
        (k >= 0).then_some(k as usize)
    }

    /// Lo que muestra el renglón `k` de la entidad `e` (lo leído del tensor: qué opción va y si
    /// está habilitada). `textos`: los valores de los textos de la app.
    pub fn renglon<'t>(&self, e: u8, k: usize, textos: &[&'t str]) -> Option<Renglon<'t>> {
        let fila = self.rel.fila(e)?;
        let ko = self.opcion_de(e, k)?;
        let o = self.rel.opciones_de(e).nth(ko)?;
        let t = self.tensor(e)?;
        let j = fila.primera as usize + ko;
        let alterna = t.bits(c0::ALTERNAS) & (1 << k) != 0;
        let texto = if alterna {
            o.en_lugar.texto
        } else {
            match self.op_texto_de[j] {
                NINGUNO => o.texto,
                i => textos.get(i as usize).copied().unwrap_or(o.texto),
            }
        };
        let atajo = match self.op_atajo_de[j] {
            NINGUNO => o.atajo,
            i => textos.get(i as usize).copied().unwrap_or(""),
        };
        Some(Renglon { texto, atajo, habilitado: t.habilitado(k as i64) })
    }

    /// Una vuelta del ciclo T. `condiciones`: bit n = la condición n de la app se cumple.
    pub fn vuelta(&mut self, entrada: &Entrada, condiciones: u128) -> Salida {
        let mut s = Salida::vacia();
        let mut e_vuelta = *entrada;
        self.aplicar_ver(condiciones);
        // Tab pasa el foco al widget enfocable siguiente (de a uno, en el orden de la tabla; con
        // Mayús, al anterior), salvo con un diálogo abierto (ahí Tab es del diálogo) o con el
        // foco en una vista (Tab es de su contenido: el editor sangra con Tab).
        let modal = (0..self.n).any(|e| self.dialogo_abierto(e as u8));
        let en_vista = (0..self.n).any(|e| self.widget(e as u8) == Some(widget::VISTA) && self.tiene_foco(e as u8));
        if entrada.suceso == Suceso::Tecla(codigo::TAB) && !modal && !en_vista && self.pasar_foco(entrada.mayus) {
            s.tomado = true;
            e_vuelta.suceso = Suceso::Nada;
        }
        // La barra de menú: pasar de un título abierto a otro (con el puntero o las flechas de
        // los costados) es del director, que mira a todos sus títulos a la vez (como el foco).
        self.pasar_de_titulo(&mut e_vuelta, &mut s);
        let abiertos_antes = self.titulos_abiertos();
        // Un suceso del ratón que ya tomó uno de más arriba: los de abajo están tapados.
        let mut tapado = false;
        // Un clic que tomó uno de más arriba: los de abajo pierden el foco (el clic fue en otro
        // lado, aunque a ellos les llegue como nada).
        let mut clic_en_otro = false;
        // El de más arriba primero (el último declarado); con el botón apretado, el que tomó el
        // clic va antes que todos al moverse y al soltar (un clic nuevo empieza de cero).
        let captor = if matches!(e_vuelta.suceso, Suceso::Movio | Suceso::Suelto) && (self.captura as usize) < self.n { Some(self.captura as usize) } else { None };
        let mut tomo_el_clic = None;
        // Después, los que tienen su lista abierta: va encima de todo (se dibuja al final), así
        // que el ratón le llega antes que a lo de abajo, aunque esté declarado más arriba.
        let abierta: u128 = (0..self.n).filter(|&e| self.tensores.as_ref()[e].bits(c0::ESTADO) & estado::ABIERTO != 0).fold(0, |b, e| b | 1 << e);
        let otro = move |e: usize| Some(e) != captor;
        let primero = (0..self.n).rev().filter(move |&e| otro(e) && abierta & (1 << e) != 0);
        let despues = (0..self.n).rev().filter(move |&e| otro(e) && abierta & (1 << e) == 0);
        for e in captor.into_iter().chain(primero).chain(despues) {
            let fila = *self.rel.fila(e as u8).expect("la fila existe");
            if self.con_ver[e] {
                self.ver_contextual(e as u8, condiciones);
                // Llamado y sin lugar para lo que se ve: no aparece, y la app lo sabe.
                let z = self.tensores.as_ref()[e].rect(Dir::c0(c0::LLAMADA_X));
                let en_zona = e_vuelta.x >= z[0] && e_vuelta.x < z[0] + z[2] && e_vuelta.y >= z[1] && e_vuelta.y < z[1] + z[3];
                if self.no_entra & (1 << e) != 0 && e_vuelta.suceso == Suceso::ClicDerecho && en_zona && (self.si_de[e] == NINGUNO || condiciones & (1 << self.si_de[e]) != 0) {
                    s.no_entra = Some(e as u8);
                }
            }
            let t = &mut self.tensores.as_mut()[e];
            // El aviso dura una vuelta.
            t.poner_bits(c0::AVISO, 0);
            let cumple = |c: u16| c == NINGUNO || condiciones & (1 << c) != 0;
            let (mut hab, mut alt): (u128, u128) = (0, 0);
            for k in 0..fila.opciones as usize {
                let j = fila.primera as usize + k;
                if self.op_alt_si[j] != NINGUNO && cumple(self.op_alt_si[j]) {
                    // La que va en su lugar: habilitada mientras se muestra.
                    alt |= 1 << k;
                    hab |= 1 << k;
                } else if cumple(self.op_si[j]) {
                    hab |= 1 << k;
                }
            }
            let vis = if self.con_ver[e] { t.bits(c0::VISIBLES) } else { todas(fila.opciones as usize) };
            // Las opciones de la app las habilitó `poner_cuantos` (todas): no son de la tabla.
            if !(fila.widget == widget::DESPLEGABLE && fila.opciones == 0) {
                t.poner_bits(c0::HABILITADOS, juntar(hab, vis));
                t.poner_bits(c0::ALTERNAS, juntar(alt, vis));
            }
            if tapado {
                // El puntero está sobre otro, que lo tapa: este no lo tiene encima.
                t.con_bits(c0::ESTADO, estado::ENCIMA, false);
            }
            if clic_en_otro {
                t.con_bits(c0::ESTADO, estado::FOCO, false);
            }
            // Apagado mientras no se cumpla su condición; alternado mientras se cumpla la otra.
            let mut est = t.bits(c0::ESTADO) & !(estado::APAGADO | estado::ACTIVO);
            if !cumple(self.si_de[e]) {
                est |= estado::APAGADO;
            }
            if self.activo_de[e] != NINGUNO && cumple(self.activo_de[e]) {
                est |= estado::ACTIVO;
            }
            t.poner_bits(c0::ESTADO, est);
            let i = self.nodo_de[e] as usize;
            // Girado, agrandado o corrido: el puntero se lleva al widget sin transformar (se lo
            // toca donde se lo ve).
            let e_suya = if crate::transformacion::transformado(t) {
                let (x, y) = crate::transformacion::al_widget(t, e_vuelta.x, e_vuelta.y);
                Entrada { x, y, ..e_vuelta }
            } else {
                e_vuelta
            };
            for g in &self.plan[i][..self.largo[i] as usize] {
                g(t, &e_suya);
            }
            // Tocado: la opción elegida lleva a la suya (la caja, el menú); si no tiene opciones,
            // a la de la fila (el botón). Cambiado (la casilla, el deslizador, la desplegable):
            // a la de la fila.
            let av = t.bits(c0::AVISO);
            if av & ((1 << aviso::TOCADO) | (1 << aviso::CAMBIADO)) != 0 {
                let destino = if av & (1 << aviso::TOCADO) != 0 && fila.opciones > 0 {
                    // El renglón elegido es la k-ésima opción que se ve.
                    let k = t.entero(c0::ELEGIDO);
                    let k = if k >= 0 && k < 128 { nesima(vis, k as u32).map_or(-1, |k| k as i64) } else { -1 };
                    if k >= 0 && k < fila.opciones as i64 {
                        let j = fila.primera as usize + k as usize;
                        if alt & (1 << k) != 0 { self.op_alt_destino[j] } else { self.op_destino[j] }
                    } else {
                        NINGUNO
                    }
                } else {
                    self.destino[e]
                };
                if destino != NINGUNO && s.n < MAX_ENTIDADES {
                    s.correr[s.n] = destino;
                    s.n += 1;
                }
            }
            // Los avisos propios (cerrar, movido, menú…), cada uno a la suya.
            for (k, &d) in self.al_de[e].iter().enumerate() {
                if av & (1 << (k + 2)) != 0 && d != NINGUNO && s.n < MAX_ENTIDADES {
                    s.correr[s.n] = d;
                    s.n += 1;
                }
            }
            if t.bits(c0::ESTADO) & estado::TOMADO != 0 && !s.tomado {
                // Los de abajo ya no lo ven: les llega solo dónde está el puntero, y si era del
                // ratón, quedan tapados.
                s.tomado = true;
                tapado = e_vuelta.suceso.de_raton();
                // (Un diálogo abierto se queda con todo, pero al cerrarse el foco sigue donde
                // estaba.)
                clic_en_otro = e_vuelta.suceso == Suceso::Clic && !es_dialogo(fila.widget) && fila.widget != widget::ARCHIVOS;
                if e_vuelta.suceso == Suceso::Clic {
                    tomo_el_clic = Some(e as u16);
                }
                e_vuelta.suceso = Suceso::Nada;
            }
        }
        // En una barra, a lo sumo un título abierto: si se abrió otro (con un clic), se cierra
        // el que estaba.
        let ahora = self.titulos_abiertos();
        for e in 0..self.n {
            if abiertos_antes & ahora & (1 << e) != 0 {
                let de = self.barra_de(e);
                if (0..self.n).any(|f| f != e && ahora & !abiertos_antes & (1 << f) != 0 && self.barra_de(f) == de) {
                    self.abrir_titulo(e, false);
                }
            }
        }
        // La captura empieza con el clic que alguien tomó y termina al soltar el botón.
        match entrada.suceso {
            Suceso::Clic => self.captura = tomo_el_clic.unwrap_or(NINGUNO),
            Suceso::Suelto => self.captura = NINGUNO,
            _ => {}
        }
        self.seguir_divisores();
        s
    }

    /// ¿Hay otro título abierto en la barra del título `e`? (Lo lee el dibujo: con uno abierto,
    /// el puntero sobre otro no lo resalta.)
    pub fn otro_abierto_en_su_barra(&self, e: u8) -> bool {
        let de = self.barra_de(e as usize);
        de.is_some() && (0..self.n).any(|f| f != e as usize && self.barra_de(f) == de && self.titulos_abiertos() & (1 << f) != 0)
    }

    /// La barra donde va la entidad `e`, si es un título de una barra.
    fn barra_de(&self, e: usize) -> Option<u8> {
        let fila = self.rel.fila(e as u8)?;
        match fila.lugar {
            Lugar::Dentro { de, .. } if fila.widget == widget::TITULO => Some(de),
            _ => None,
        }
    }

    /// Los títulos abiertos: bit e = la entidad e.
    fn titulos_abiertos(&self) -> u128 {
        let mut b = 0;
        for e in 0..self.n {
            if self.barra_de(e).is_some() && self.tensores.as_ref()[e].bits(c0::ESTADO) & estado::ABIERTO != 0 {
                b |= 1 << e;
            }
        }
        b
    }

    /// Abre o cierra la lista de un título, sin nada marcado.
    fn abrir_titulo(&mut self, e: usize, si: bool) {
        let t = &mut self.tensores.as_mut()[e];
        t.con_bits(c0::ESTADO, estado::ABIERTO, si);
        t.poner_entero(c0::MARCADO, tensor::NINGUNO);
        t.poner_rect(Dir::nueva(capa::RESALTADO, cn::ZONA_X), [Q64::CERO; 4]);
    }

    /// Con un título abierto: las flechas de los costados abren el de al lado (dando la vuelta)
    /// y se toman; el puntero sobre otro título de la misma barra lo abre.
    fn pasar_de_titulo(&mut self, entrada: &mut Entrada, s: &mut Salida) {
        let Some(a) = (0..self.n).find(|&e| self.titulos_abiertos() & (1 << e) != 0) else { return };
        let de = self.barra_de(a);
        let hermano = |d: &Self, e: usize| e != a && d.barra_de(e) == de;
        let b = match entrada.suceso {
            Suceso::Tecla(codigo::DERECHA) => (1..self.n).map(|k| (a + k) % self.n).find(|&e| hermano(self, e)),
            Suceso::Tecla(codigo::IZQUIERDA) => (1..self.n).map(|k| (a + self.n - k) % self.n).find(|&e| hermano(self, e)),
            Suceso::Movio => (0..self.n).find(|&e| {
                let [x, y, w, h] = self.tensores.as_ref()[e].rect(Dir::c0(c0::LUGAR_X));
                hermano(self, e) && entrada.x >= x && entrada.x < x + w && entrada.y >= y && entrada.y < y + h
            }),
            _ => None,
        };
        let flecha = matches!(entrada.suceso, Suceso::Tecla(codigo::DERECHA | codigo::IZQUIERDA));
        if flecha {
            // Las flechas de los costados son de la barra mientras hay un título abierto.
            s.tomado = true;
            entrada.suceso = Suceso::Nada;
        }
        if let Some(b) = b {
            self.abrir_titulo(a, false);
            self.abrir_titulo(b, true);
        }
    }

    /// Pasa el foco al widget enfocable que sigue al que lo tiene (o al primero). `false` si no
    /// hay ninguno enfocable y a la vista.
    fn pasar_foco(&mut self, atras: bool) -> bool {
        let n = self.n;
        let enfocable = |d: &Self, e: usize| {
            let w = d.rel.fila(e as u8).and_then(|f| def(f.widget));
            w.is_some_and(|w| w.enfocable) && d.tensores.as_ref()[e].visible()
        };
        let ahora = (0..n).find(|&e| self.tensores.as_ref()[e].bits(c0::ESTADO) & estado::FOCO != 0);
        let sig = if atras {
            // Para atrás: desde el anterior al que lo tiene (sin ninguno, desde el último).
            let desde = ahora.map_or(n - 1, |a| (a + n - 1) % n);
            (0..n).map(|k| (desde + n - k) % n).find(|&e| enfocable(self, e))
        } else {
            let desde = ahora.map_or(0, |a| a + 1);
            (0..n).map(|k| (desde + k) % n).find(|&e| enfocable(self, e))
        };
        let Some(sig) = sig else { return false };
        self.enfocar(sig as u8)
    }

    /// Le da el foco a una entidad (y se lo saca a las demás). `false` si no existe o no puede
    /// tener el foco.
    #[must_use = "devuelve false si la entidad no existe o no puede tener el foco"]
    pub fn enfocar(&mut self, entidad: u8) -> bool {
        let Some(w) = self.rel.fila(entidad).and_then(|f| def(f.widget)) else { return false };
        if !w.enfocable {
            return false;
        }
        for (e, t) in self.tensores.as_mut()[..self.n].iter_mut().enumerate() {
            t.con_bits(c0::ESTADO, estado::FOCO, e == entidad as usize);
        }
        true
    }

    /// Le saca el foco a todas (la app lo pasó a algo suyo, fuera del director).
    pub fn sin_foco(&mut self) {
        for t in self.tensores.as_mut()[..self.n].iter_mut() {
            t.con_bits(c0::ESTADO, estado::FOCO, false);
        }
    }

    /// El valor de una entidad (la casilla: 0 o 1; el deslizador: su número). `None` si no
    /// existe o no lleva valor.
    pub fn valor(&self, entidad: u8) -> Option<Q64> {
        let w = self.rel.fila(entidad).and_then(|f| def(f.widget))?;
        if w.valor == Valor::Sin {
            return None;
        }
        self.tensor(entidad).map(|t| t.valor())
    }

    /// La app pone el valor de una entidad (no avisa «cambiado»: lo cambió ella). `false` si no
    /// existe, no lleva valor o queda fuera de su rango.
    #[must_use = "devuelve false si la entidad no lleva valor o queda fuera de su rango"]
    pub fn poner_valor(&mut self, entidad: u8, v: Q64) -> bool {
        if self.valor(entidad).is_none() {
            return false;
        }
        let renglon = self.widget(entidad).and_then(def).is_some_and(|w| w.valor == Valor::Renglon);
        let t = &mut self.tensores.as_mut()[entidad as usize];
        if !t.poner_valor(v) {
            return false;
        }
        if renglon {
            // En la desplegable lo elegido es el valor: las flechas siguen desde acá.
            t.poner_entero(c0::ELEGIDO, v.piso());
        }
        true
    }

    /// El texto de la opción `k` (en el orden de la tabla) de una entidad: el nombre de una
    /// porción de la dona. `None` si no existe.
    pub fn texto_opcion(&self, entidad: u8, k: usize) -> Option<&'static str> {
        self.rel.opciones_de(entidad).nth(k).map(|o| o.texto)
    }

    /// Cuántas opciones tiene una entidad (las porciones de una dona).
    pub fn cuantas_opciones(&self, entidad: u8) -> usize {
        self.rel.fila(entidad).map_or(0, |f| f.opciones as usize)
    }

    /// La app pone lo que vale la porción `k` de la dona `entidad`. `false` si no es una dona,
    /// no tiene esa porción o el valor es negativo.
    #[must_use = "devuelve false si no es una dona, no tiene esa porción o el valor es negativo"]
    pub fn poner_parte(&mut self, entidad: u8, k: usize, v: Q64) -> bool {
        let lleva = match self.widget(entidad) {
            Some(widget::DONA) => v.0 >= 0,
            Some(widget::BRAZO) => true,
            _ => false,
        };
        if !lleva || k >= self.cuantas_opciones(entidad) {
            return false;
        }
        self.tensores.as_mut()[entidad as usize].poner_parte(k, v)
    }

    /// Mueve la luz que corre por el borde de una entidad al momento `ms` (milisegundos desde
    /// que arrancó): la fase es lo que va de la vuelta. `false` si no tiene luz que corre o si
    /// la luz no se movió (no hace falta dibujar).
    pub fn mover_luz(&mut self, entidad: u8, ms: u64) -> bool {
        let Some(l) = self.tensor(entidad).and_then(|t| t.luz_que_corre()) else { return false };
        let vuelta = l.vuelta_ms.max(1) as u64;
        let fase = Q64::de_fraccion((ms % vuelta) as i64, vuelta as i64);
        self.tensores.as_mut()[entidad as usize].poner_fase_luz(fase)
    }

    /// La etiqueta de una entidad (el texto de su fila: «Guardar»).
    pub fn etiqueta(&self, entidad: u8) -> Option<&'static str> {
        self.rel.fila(entidad).map(|f| f.etiqueta)
    }

    /// La ayuda de una entidad (el botón con ícono): la suya, o su etiqueta si no tiene.
    pub fn ayuda(&self, entidad: u8) -> Option<&'static str> {
        self.rel.fila(entidad).map(|f| if f.ayuda.is_empty() { f.etiqueta } else { f.ayuda })
    }

    /// ¿La ayuda del botón con ícono `entidad` la da la app al dibujar? (`ayuda_de_la_app`.)
    pub fn ayuda_de_la_app(&self, entidad: u8) -> bool {
        self.rel.fila(entidad).is_some_and(|f| f.ayuda_de_la_app)
    }

    /// Qué widget es una entidad (su número en el catálogo Widgets).
    pub fn widget(&self, entidad: u8) -> Option<u8> {
        self.rel.fila(entidad).map(|f| f.widget)
    }

    /// Cambia cómo se porta una entidad adentro de un contenedor que reparte (su casilla 31; la
    /// parte del reparto, si es un contenedor, no se toca) y vuelve a colocar todo. Si así algo
    /// ya no entra, lo dice y queda como estaba.
    pub fn poner_acomodo(&mut self, entidad: u8, a: Acomodo) -> Result<(), ErrorCarga> {
        if entidad as usize >= self.n {
            return Err(ErrorCarga::nuevo(TipoError::NoEsFijo, entidad));
        }
        let t = &mut self.tensores.as_mut()[entidad as usize];
        let antes = t.bits(c0::ACOMODO);
        t.poner_bits(c0::ACOMODO, acomodo::sin_acomodo(antes) | a.bits());
        if let Err(err) = self.colocar_todos() {
            self.tensores.as_mut()[entidad as usize].poner_bits(c0::ACOMODO, antes);
            let _ = self.colocar_todos();
            return Err(err);
        }
        Ok(())
    }

    /// Cómo se porta una entidad adentro de un contenedor que reparte (lo que guarda su casilla
    /// 31); sin declarar, [`Acomodo::QUIETO`]. `None` si no existe.
    pub fn acomodo(&self, entidad: u8) -> Option<Acomodo> {
        self.tensor(entidad).map(|t| Acomodo::de(t.bits(c0::ACOMODO)).unwrap_or(Acomodo::QUIETO))
    }

    /// Lo menos que mide una entidad para que entre todo lo que lleva adentro: para un
    /// contenedor que reparte, la suma de sus hijos con su margen y su separación; para lo
    /// demás, lo que pide su texto (o su mínimo declarado, si es mayor). Sirve para ponerle a
    /// la ventana del escritorio su tamaño mínimo. `None` si no existe.
    pub fn minimo(&self, entidad: u8) -> Option<(i64, i64)> {
        if entidad as usize >= self.n {
            return None;
        }
        Some(self.minimo_de(entidad))
    }

    /// El tensor de una entidad (para dibujarlo o leerlo).
    pub fn tensor(&self, entidad: u8) -> Option<&TensorWidget> {
        if (entidad as usize) < self.n { Some(&self.tensores.as_ref()[entidad as usize]) } else { None }
    }

    /// Enciende o apaga la capa `capa` (1 a 6: Contenido … Reserva) de una entidad: el «ojo» de
    /// la capa. Es lo que cambia un tema (el del CNC apaga Resaltado y Brillo y deja la Sombra, por el relieve); el widget y
    /// su lógica no cambian. `false` si no existe la entidad o la capa (la 0, la transformación,
    /// siempre está; el bit 7, «a la vista», lo pone su lógica).
    #[must_use = "devuelve false si la entidad o la capa no existen"]
    pub fn encender(&mut self, entidad: u8, capa: u8, si: bool) -> bool {
        if entidad as usize >= self.n || capa == 0 || capa as usize >= MATRICES {
            return false;
        }
        self.tensores.as_mut()[entidad as usize].con_bits(c0::ACTIVAS, 1 << capa, si);
        true
    }

    /// Qué matrices de una entidad cambiaron desde la última vez (bit n = la matriz n), y
    /// borra las señales: es lo que se manda por el bus como aviso de capa.
    pub fn tomar_cambios(&mut self, entidad: u8) -> u8 {
        if entidad as usize >= self.n {
            return 0;
        }
        let t = &mut self.tensores.as_mut()[entidad as usize];
        let mut m = 0u8;
        for mi in 0..MATRICES {
            if (0..CASILLAS).any(|c| t.control(Dir::nueva(mi as u8, c as u8)) & CAMBIO != 0) {
                m |= 1 << mi;
            }
        }
        t.limpiar_cambios();
        m
    }

    /// Cuántos widgets hay.
    pub const fn len(&self) -> usize {
        self.n
    }

    pub const fn is_empty(&self) -> bool {
        self.n == 0
    }
}

/// Los nombres de los paneles, en un arreglo fijo.
struct Nombres([&'static str; MAX_PANELES]);

impl Nombres {
    fn as_slice(&self, n: usize) -> &[&'static str] {
        &self.0[..n]
    }
}

/// El número de `nombre` en `lista` ("" = ninguno). Si no está, el error con el más
/// parecido.
/// El lugar de `nombre` en `lista` ([`NINGUNO`] si `nombre` es ""); si no está, el error
/// `tipo` de la entidad `e`, con el nombre más parecido de la lista como sugerencia.
pub fn buscar_nombre(nombre: &'static str, lista: &[&'static str], tipo: TipoError, e: u8) -> Result<u16, ErrorCarga> {
    if nombre.is_empty() {
        return Ok(NINGUNO);
    }
    if let Some(i) = lista.iter().position(|&x| x == nombre) {
        return Ok(i as u16);
    }
    Err(ErrorCarga { nombre, sugerencia: parecido(nombre, lista), ..ErrorCarga::nuevo(tipo, e) })
}

/// El nombre de la lista más parecido a `a`, si se parece lo bastante (a lo sumo un tercio
/// de letras cambiadas, y al menos una).
fn parecido(a: &str, lista: &[&'static str]) -> Option<&'static str> {
    let mut mejor: Option<(usize, &'static str)> = None;
    for &b in lista {
        if let Some(d) = distancia(a.as_bytes(), b.as_bytes()) {
            if d <= (a.len() / 3).max(1) && mejor.is_none_or(|(m, _)| d < m) {
                mejor = Some((d, b));
            }
        }
    }
    mejor.map(|(_, b)| b)
}

/// Cuántas letras hay que cambiar, agregar o sacar para pasar de `a` a `b` (`None` si alguno
/// pasa de 64 bytes). Dos filas fijas.
fn distancia(a: &[u8], b: &[u8]) -> Option<usize> {
    const MAX: usize = 64;
    if a.len() > MAX || b.len() > MAX {
        return None;
    }
    let mut antes = [0usize; MAX + 1];
    let mut ahora = [0usize; MAX + 1];
    for (j, v) in antes.iter_mut().enumerate().take(b.len() + 1) {
        *v = j;
    }
    for i in 1..=a.len() {
        ahora[0] = i;
        for j in 1..=b.len() {
            let cambio = antes[j - 1] + (a[i - 1] != b[j - 1]) as usize;
            ahora[j] = cambio.min(antes[j] + 1).min(ahora[j - 1] + 1);
        }
        antes = ahora;
    }
    Some(antes[b.len()])
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::relaciones::{ErrorRelacion, Opcion};
    use crate::tensor::NINGUNO as SIN_RENGLON;
    use rustgraph_catalogo::{capa, widget};
    use rustgraph_teclado::codigo;

    const FUNCIONES: [&str; 6] = ["preguntar", "explicar", "insertar", "limpiar", "parar", "modelo"];
    const CONDICIONES: [&str; 2] = ["hay_codigo", "corriendo"];
    const TEXTOS: [&str; 1] = ["modelo"];
    const HAY_CODIGO: u128 = 1;
    const CORRIENDO: u128 = 2;

    fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    /// El panel IA: 1000 × 400 en (0, 600), en una pantalla de 1000 × 1000.
    fn app() -> Aplicacion<'static> {
        static PANELES: [(&str, [Q64; 4]); 2] = [("IA", [Q64(0), Q64(600 << 64), Q64(1000 << 64), Q64(400 << 64)]), ("Terminal", [Q64(0), Q64(0), Q64(1000 << 64), Q64(600 << 64)])];
        Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &PANELES, pantalla: [q(1000), q(1000)] }
    }

    /// El ensayo de la norma.
    fn ia() -> Relaciones<4, 300> {
        let mut r = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion(Opcion::nueva("Preguntar", "preguntar").atajo("Enter")).unwrap();
        r.opcion(Opcion::nueva("Explicar el código", "explicar")).unwrap();
        r.opcion(Opcion::nueva("Insertar el código", "insertar").si("hay_codigo")).unwrap();
        r
    }

    fn tensores() -> [TensorWidget; 4] {
        core::array::from_fn(|_| TensorWidget::nuevo())
    }

    /// El centro de la opción `k` de la entidad `e`.
    fn centro<S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>, const R: usize, const O: usize>(d: &Director<S, R, O>, e: u8, k: i64) -> (i64, i64) {
        let [x, y, w, _] = d.tensor(e).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        (x + w / 2, y + medida::MARGEN + k * medida::ALTO_OPCION + medida::ALTO_OPCION / 2)
    }

    fn texto(err: ErrorCarga) -> std::string::String {
        let mut b = [0u8; LARGO_MENSAJE];
        std::string::String::from(err.escribir(&mut b).expect("entra en LARGO_MENSAJE"))
    }

    #[test]
    fn la_version_de_las_relaciones_se_revisa_al_cargar() {
        let r = ia();
        assert_eq!(r.version(), rustgraph_catalogo::VERSION);
        let vieja = ia().con_version(0);
        let mut ts = tensores();
        assert!(Director::cargar(&vieja, &app(), &mut ts).is_ok(), "una versión más vieja vale: los números no cambian");
        let nueva = ia().con_version(rustgraph_catalogo::VERSION + 1);
        let mut ts = tensores();
        let Err(e) = Director::cargar(&nueva, &app(), &mut ts) else { panic!("una versión más nueva no carga") };
        assert_eq!(e.tipo, TipoError::OtraVersion);
        assert!(texto(e).contains("actualizá RustGraph"), "{}", texto(e));
        // El mensaje que no entra lo dice.
        let mut chico = [0u8; 10];
        assert!(e.escribir(&mut chico).is_err());
    }

    #[test]
    fn la_caja_del_ensayo_se_carga_y_lleva_a_la_funcion_de_la_app() {
        let r = ia();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        let t = d.tensor(0).unwrap();
        // Pegada al borde derecho del panel, arriba, con sus 3 opciones.
        let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        assert_eq!((x + w, y, h), (1000 - 8, 608, 3 * 30 + 12));
        assert_eq!(t.entero(c0::RENGLONES), 3);
        assert!(!t.visible(), "nace escondida");
        assert!(t.encendida(capa::BORDE) && t.encendida(capa::SOMBRA));
        assert_eq!(t.bits(c0::LOGICA) as u16, Clave::nueva(cat::LOGICA, rustgraph_catalogo::logica::CAJA).bits());
        // Aparece en el borde; se toca «Explicar»; la app solo corre «explicar».
        assert_eq!(d.vuelta(&Entrada::en(990, 700, Suceso::Movio), 0).n, 0);
        assert!(d.tensor(0).unwrap().visible());
        let (cx, cy) = centro(&d, 0, 1);
        let s = d.vuelta(&Entrada::en(cx, cy, Suceso::Clic), 0);
        assert!(s.tomado);
        assert_eq!(s.funciones(), [1], "explicar es la función 1 de la app");
        assert!(!d.tensor(0).unwrap().visible());
        // La vuelta siguiente no repite nada: el aviso duró una vuelta.
        assert_eq!(d.vuelta(&Entrada::en(cx, cy, Suceso::Nada), 0).n, 0);
    }

    /// El lugar de una entidad, en enteros.
    fn lugar<S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>, const R: usize, const O: usize>(d: &Director<S, R, O>, e: u8) -> [i64; 4] {
        d.tensor(e).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso())
    }

    const ADENTRO: Lugar = Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO };
    const LLENA: Acomodo = Acomodo { estirar_ancho: true, estirar_alto: true, ..Acomodo::QUIETO };

    /// Un panel de `ancho` × `alto` que reparte en fila pareja (12, 12) tres botones que se
    /// estiran, como la fila de la biblioteca del escritorio.
    fn tres_botones(ancho: i64, alto: i64) -> Relaciones<4, 0> {
        let mut r = Relaciones::nueva();
        r.agregar(widget::PANEL, "Fila", Lugar::En([q(0), q(0), q(ancho), q(alto)]), "").unwrap();
        r.reparto(Reparto { direccion: crate::Direccion::Fila, pareja: true, separacion: 12, margen: 12 }).unwrap();
        for n in ["Uno", "Dos", "Tres"] {
            r.agregar(widget::BOTON, n, ADENTRO, "preguntar").unwrap();
            r.acomodo(LLENA).unwrap();
        }
        r
    }

    #[test]
    fn el_panel_que_reparte_deja_los_botones_como_el_escritorio() {
        // A 412 de ancho, los mismos que la fila del escritorio: 12/122, 146/121, 279/121. El
        // botón mide 40 de alto (el de la biblioteca del escritorio, 34).
        let r = tres_botones(412, 64);
        let mut ts = tensores();
        let d = Director::cargar(&r, &app(), &mut ts).unwrap();
        assert_eq!([lugar(&d, 1), lugar(&d, 2), lugar(&d, 3)], [[12, 12, 122, 40], [146, 12, 121, 40], [279, 12, 121, 40]]);
        assert_eq!(d.acomodo(1), Some(LLENA), "lo guarda su casilla 31");
        assert_eq!(d.acomodo(0), Some(Acomodo::QUIETO), "el panel no declaró el suyo");
    }

    #[test]
    fn al_cambiar_el_tamano_se_reparte_de_nuevo_y_si_no_entra_lo_dice() {
        let r = tres_botones(412, 64);
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        d.poner_lugar(0, [q(0), q(0), q(612), q(100)]).unwrap();
        // 612 − 48 = 564: 188 cada uno; a lo alto, 100 − 24.
        assert_eq!([lugar(&d, 1), lugar(&d, 2), lugar(&d, 3)], [[12, 12, 188, 76], [212, 12, 188, 76], [412, 12, 188, 76]]);
        // Lo menos: tres veces el botón más ancho (su texto en negrita con su relleno), con la
        // separación y el margen; a lo alto, el botón y el margen.
        let (w, h) = d.minimo(0).unwrap();
        let boton = ancho_texto_con("Tres", &Fuente::NEGRITA) as i64 + 2 * medida::RELLENO;
        assert_eq!((w, h), (3 * boton.max(ancho_texto_con("Uno", &Fuente::NEGRITA) as i64 + 24) + 2 * 12 + 2 * 12, 40 + 24));
        let Err(e) = d.poner_lugar(0, [q(0), q(0), q(w - 1), q(h)]) else { panic!("uno menos no entra") };
        assert_eq!(e.tipo, TipoError::NoEntraReparto);
        assert!(texto(e).contains("necesita"), "{}", texto(e));
        assert_eq!(lugar(&d, 1), [12, 12, 188, 76], "queda como estaba");
        d.poner_lugar(0, [q(0), q(0), q(w), q(h)]).unwrap();
    }

    #[test]
    fn la_ventana_reparte_debajo_de_su_cabecera_y_una_fila_adentro_crece_con_ella() {
        // Una ventana que reparte en columna: arriba una fila (un panel que reparte) con un
        // botón quieto y uno que se estira; abajo una etiqueta al centro.
        let mut r: Relaciones<6, 0> = Relaciones::nueva();
        r.agregar(widget::VENTANA, "Ventana", Lugar::En([q(0), q(0), q(600), q(300)]), "").unwrap();
        r.reparto(Reparto { direccion: crate::Direccion::Columna, pareja: false, separacion: 10, margen: 10 }).unwrap();
        r.agregar(widget::PANEL, "Fila", ADENTRO, "").unwrap();
        r.reparto(Reparto { direccion: crate::Direccion::Fila, pareja: false, separacion: 8, margen: 0 }).unwrap();
        let en_fila = Lugar::Dentro { de: 1, ancho: Q64::CERO, alto: Q64::CERO };
        r.agregar(widget::BOTON, "Abrir", en_fila, "preguntar").unwrap();
        r.agregar(widget::BOTON, "Se estira", en_fila, "explicar").unwrap();
        r.acomodo(LLENA).unwrap();
        r.agregar(widget::ETIQUETA, "Listo", ADENTRO, "").unwrap();
        r.acomodo(Acomodo { alinear_ancho: crate::Alinear::Centro, ..Acomodo::QUIETO }).unwrap();
        let mut ts: [TensorWidget; 6] = core::array::from_fn(|_| TensorWidget::nuevo());
        let d = Director::cargar(&r, &app(), &mut ts).unwrap();
        let cabecera = ALTO_CABECERA;
        // La fila: debajo de la cabecera, a lo ancho de la ventana menos el margen. Se estira a
        // lo alto porque algo de adentro se estira: se queda con lo que deja la etiqueta.
        let fila = lugar(&d, 1);
        assert_eq!((fila[0], fila[1], fila[2]), (10, cabecera + 10, 580));
        assert_eq!(fila[3], 300 - cabecera - 10 - 10 - 16 - 10, "todo el alto menos la etiqueta (16), la separación y el margen");
        // Adentro de la fila: el quieto con su mínimo; el otro, el resto.
        let abrir = lugar(&d, 2);
        let estira = lugar(&d, 3);
        let ancho_abrir = ancho_texto_con("Abrir", &Fuente::NEGRITA) as i64 + 2 * medida::RELLENO;
        assert_eq!(abrir, [10, fila[1], ancho_abrir, fila[3]]);
        assert_eq!(estira, [10 + ancho_abrir + 8, fila[1], 580 - ancho_abrir - 8, fila[3]]);
        // La etiqueta, al centro a lo ancho y al pie.
        let etiqueta = lugar(&d, 4);
        let ancho_listo = ancho_texto_con("Listo", &Fuente::NORMAL) as i64;
        assert_eq!(etiqueta, [10 + (580 - ancho_listo) / 2, fila[1] + fila[3] + 10, ancho_listo, 16]);
        // Lo menos de la ventana: la cabecera, los márgenes, la fila y la etiqueta.
        let (_, h) = d.minimo(0).unwrap();
        assert_eq!(h, cabecera + 10 + 40 + 10 + 16 + 10);
    }

    #[test]
    fn el_acomodo_se_cambia_despues_y_se_reparte_de_nuevo() {
        let mut r: Relaciones<4, 0> = Relaciones::nueva();
        r.agregar(widget::PANEL, "Fila", Lugar::En([q(0), q(0), q(400), q(64)]), "").unwrap();
        r.reparto(Reparto { direccion: crate::Direccion::Fila, pareja: false, separacion: 0, margen: 0 }).unwrap();
        r.agregar(widget::BOTON, "A", ADENTRO, "preguntar").unwrap();
        r.agregar(widget::BOTON, "B", ADENTRO, "explicar").unwrap();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        let a = lugar(&d, 1)[2];
        assert_eq!(lugar(&d, 2)[0], a, "nadie se estira: B pegado a A");
        d.poner_acomodo(1, Acomodo { estirar_ancho: true, ..Acomodo::QUIETO }).unwrap();
        assert_eq!(lugar(&d, 2)[0] + lugar(&d, 2)[2], 400, "A se estira y empuja a B contra el borde");
        assert!(d.reparto_de(0).is_some(), "cambiar el acomodo no toca el reparto");
        // Un mínimo que no entra: lo dice y queda como estaba.
        let Err(e) = d.poner_acomodo(1, Acomodo { minimo: (500, 0), ..Acomodo::QUIETO }) else { panic!("no entra") };
        assert_eq!(e.tipo, TipoError::NoEntraReparto);
        assert_eq!(d.acomodo(1).map(|a| a.estirar_ancho), Some(true));
    }

    #[test]
    fn solo_reparten_el_panel_y_la_ventana_y_hasta_dieciseis() {
        let mut r: Relaciones<4, 0> = Relaciones::nueva();
        r.agregar(widget::BOTON, "B", Lugar::En([q(0), q(0), q(100), q(40)]), "preguntar").unwrap();
        assert_eq!(r.reparto(Reparto { direccion: crate::Direccion::Fila, pareja: true, separacion: 0, margen: 0 }), Err(ErrorRelacion::NoReparte));
        let mut r: Relaciones<20, 0> = Relaciones::nueva();
        r.agregar(widget::PANEL, "Lleno", Lugar::En([q(0), q(0), q(1000), q(500)]), "").unwrap();
        r.reparto(Reparto { direccion: crate::Direccion::Columna, pareja: false, separacion: 0, margen: 0 }).unwrap();
        for _ in 0..17 {
            r.agregar(widget::ETIQUETA, "x", ADENTRO, "").unwrap();
        }
        let mut ts: [TensorWidget; 20] = core::array::from_fn(|_| TensorWidget::nuevo());
        let Err(e) = Director::cargar(&r, &app(), &mut ts) else { panic!("17 no se reparten") };
        assert_eq!((e.tipo, e.tiene, e.entran), (TipoError::DemasiadosHijos, 17, 16));
    }

    #[test]
    fn la_condicion_de_la_app_habilita_la_opcion() {
        let r = ia();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        d.vuelta(&Entrada::en(990, 700, Suceso::Movio), 0);
        let (cx, cy) = centro(&d, 0, 2);
        let s = d.vuelta(&Entrada::en(cx, cy, Suceso::Clic), 0);
        assert!(s.tomado && s.n == 0, "sin código, «Insertar» está apagada: el clic es de la caja pero no lleva a nada");
        let s = d.vuelta(&Entrada::en(cx, cy, Suceso::Clic), HAY_CODIGO);
        assert_eq!(s.funciones(), [2]);
    }

    #[test]
    fn el_de_arriba_toma_el_suceso_y_los_de_abajo_no_lo_ven() {
        // Dos cajas en el mismo panel: la segunda (declarada después) queda arriba.
        let mut r: Relaciones<4, 16> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion(Opcion::nueva("Preguntar", "preguntar")).unwrap();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion(Opcion::nueva("Limpiar", "limpiar")).unwrap();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        d.vuelta(&Entrada::en(990, 700, Suceso::Movio), 0);
        let (cx, cy) = centro(&d, 1, 0);
        let s = d.vuelta(&Entrada::en(cx, cy, Suceso::Clic), 0);
        assert_eq!(s.funciones(), [3], "solo la de arriba: limpiar");
        assert!(d.tensor(0).unwrap().visible(), "la de abajo no vio el clic");
    }

    #[test]
    fn un_nombre_mal_escrito_se_dice_al_cargar_con_el_parecido() {
        let mut r: Relaciones<2, 4> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion(Opcion::nueva("Preguntar", "pregunatr")).unwrap();
        let mut ts = tensores();
        let err = Director::cargar(&r, &app(), &mut ts).err().unwrap();
        assert_eq!((err.tipo, err.sugerencia), (TipoError::SinDestino, Some("preguntar")));
        assert_eq!(texto(err), "no hay ninguna función «pregunatr» en la app; ¿quisiste decir «preguntar»?");

        let mut r: Relaciones<2, 4> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion(Opcion::nueva("Insertar", "insertar").si("hay_cosas_raras")).unwrap();
        let err = Director::cargar(&r, &app(), &mut ts).err().unwrap();
        assert_eq!(texto(err), "no hay ninguna condición «hay_cosas_raras» en la app; agregá la condición a la app o corregí el nombre");

        let mut r: Relaciones<2, 4> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("Ia"), "").unwrap();
        let err = Director::cargar(&r, &app(), &mut ts).err().unwrap();
        assert_eq!(texto(err), "no hay ningún panel «Ia» en la app; ¿quisiste decir «IA»?");
    }

    #[test]
    fn si_las_opciones_no_entran_lo_dice_con_cuantas_sobran() {
        let mut r: Relaciones<1, 128> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        for _ in 0..40 {
            r.opcion(Opcion::nueva("Una opción", "")).unwrap();
        }
        let mut ts = tensores();
        let err = Director::cargar(&r, &app(), &mut ts).err().unwrap();
        // Hasta el pie del panel (1000 - 8) menos los márgenes, de a 30: 32 opciones.
        assert_eq!((err.tipo, err.tiene, err.entran), (TipoError::NoEntra, 40, 32));
        assert_eq!(texto(err), "la lista de «IA» tiene 40 opciones y entran 32 en su lugar (el panel de la caja, la zona del menú contextual); agrandalo o sacá 8");
    }

    #[test]
    fn faltan_tensores() {
        let r = ia();
        let mut ts: [TensorWidget; 0] = [];
        let err = Director::cargar(&r, &app(), &mut ts).err().unwrap();
        assert_eq!(texto(err), "hay 1 widgets y diste lugar para 0; da más lugar (bytes_memoria)");
        assert_eq!(bytes_memoria(128), 128 * core::mem::size_of::<TensorWidget>());
        assert!(bytes_memoria(128) < 512 * 1024, "128 widgets entran en medio MB");
    }

    #[test]
    fn al_mover_el_panel_la_caja_va_con_el() {
        let r = ia();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        d.poner_panel("IA", [q(0), q(500), q(800), q(500)]).unwrap();
        let [x, y, w, _] = d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        assert_eq!((x + w, y), (800 - 8, 508));
        assert_eq!(d.tensor(0).unwrap().rect(Dir::c0(c0::LLAMADA_X))[0], q(800 - 24));
        // Un panel bajo, abajo de la pantalla: la caja sube por encima de él (como la original).
        d.poner_panel("IA", [q(0), q(900), q(800), q(30)]).unwrap();
        assert_eq!(d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X))[1], q(930 - 8 - 102));
        d.poner_panel("IA", [q(0), q(500), q(800), q(500)]).unwrap();
        // Pegado arriba de la pantalla ya no tiene adónde subir: lo dice y la caja queda donde
        // estaba.
        let err = d.poner_panel("IA", [q(0), q(0), q(800), q(50)]).err().unwrap();
        assert_eq!(err.tipo, TipoError::NoEntra);
        let [x, y, w, _] = d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        assert_eq!((x + w, y), (800 - 8, 508));
    }

    #[test]
    fn los_cambios_se_toman_una_vez_por_matriz() {
        let r = ia();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        assert_ne!(d.tomar_cambios(0) & 1, 0, "cargar escribió la matriz 0");
        assert_eq!(d.tomar_cambios(0), 0, "ya se tomaron");
        d.vuelta(&Entrada::en(990, 700, Suceso::Movio), 0);
        let (cx, cy) = centro(&d, 0, 0);
        d.vuelta(&Entrada::en(cx, cy, Suceso::Movio), 0);
        assert_ne!(d.tomar_cambios(0) & (1 << capa::RESALTADO), 0, "el resaltado cambió de lugar");
        assert_eq!(d.tomar_cambios(9), 0);
    }

    #[test]
    fn mismo_mapa_mismas_entradas_mismo_resultado() {
        let r = ia();
        let pasos = [(990, 700, Suceso::Movio, 0), (900, 625, Suceso::Movio, 0), (900, 685, Suceso::Clic, HAY_CODIGO), (10, 10, Suceso::Tecla(codigo::ESC), 0)];
        let (mut ta, mut tb) = (tensores(), tensores());
        let mut a = Director::cargar(&r, &app(), &mut ta).unwrap();
        let mut b = Director::cargar(&r, &app(), &mut tb).unwrap();
        for (x, y, s, c) in pasos {
            assert_eq!(a.vuelta(&Entrada::en(x, y, s), c), b.vuelta(&Entrada::en(x, y, s), c));
        }
        assert_eq!(a.tensor(0), b.tensor(0));
        assert_eq!(a.tensor(0).unwrap().entero(c0::MARCADO), SIN_RENGLON);
    }

    #[test]
    fn la_opcion_en_su_lugar_y_el_texto_de_la_app() {
        let mut r: Relaciones<1, 4> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion(Opcion::nueva("Preguntar", "preguntar").atajo("Enter").o("Parar la respuesta", "corriendo", "parar")).unwrap();
        r.opcion(Opcion::nueva("Cambiar de modelo", "modelo").atajo_de("modelo")).unwrap();
        // Los tensores, adentro del director (son pocos).
        let mut d = Director::cargar(&r, &app(), [TensorWidget::nuevo()]).unwrap();
        let ancho = |d: &Director<[TensorWidget; 1], 1, 4>| d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X))[2];
        let antes = ancho(&d);
        d.poner_textos(&["un-modelo-de-nombre-muy-largo:70b"]).unwrap();
        assert!(ancho(&d) > antes, "la caja se ensancha con el texto de la app");
        let textos = ["qwen:7b"];
        d.vuelta(&Entrada::en(990, 700, Suceso::Movio), 0);
        assert_eq!(d.renglon(0, 0, &textos), Some(Renglon { texto: "Preguntar", atajo: "Enter", habilitado: true }));
        assert_eq!(d.renglon(0, 1, &textos), Some(Renglon { texto: "Cambiar de modelo", atajo: "qwen:7b", habilitado: true }));
        // Mientras corre, el mismo renglón es «Parar la respuesta» y lleva a parar.
        d.vuelta(&Entrada::en(990, 700, Suceso::Movio), CORRIENDO);
        assert_eq!(d.renglon(0, 0, &textos).unwrap().texto, "Parar la respuesta");
        let (cx, cy) = centro(&d, 0, 0);
        assert_eq!(d.vuelta(&Entrada::en(cx, cy, Suceso::Clic), CORRIENDO).funciones(), [4]);
        assert_eq!(d.renglon(0, 9, &textos), None);
    }

    #[test]
    fn el_texto_del_renglon_lo_da_la_app() {
        // Una caja con dos renglones cuyo texto es de la app (las máquinas del taller): sin
        // valor, el suyo; con valor, el de la app, y la caja se ensancha con él.
        let mut r: Relaciones<1, 4> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion(Opcion::nueva("Máquina 1", "preguntar").texto_de("modelo")).unwrap();
        r.opcion(Opcion::nueva("Otra", "parar")).unwrap();
        let mut d = Director::cargar(&r, &app(), [TensorWidget::nuevo()]).unwrap();
        let ancho = |d: &Director<[TensorWidget; 1], 1, 4>| d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X))[2];
        let antes = ancho(&d);
        d.vuelta(&Entrada::en(990, 700, Suceso::Movio), 0);
        assert_eq!(d.renglon(0, 0, &[]).unwrap().texto, "Máquina 1", "sin valor, el suyo");
        let largo = "Router del taller con cabezal de cinco ejes";
        d.poner_textos(&[largo]).unwrap();
        assert!(ancho(&d) > antes, "la caja se ensancha con el texto de la app");
        assert_eq!(d.renglon(0, 0, &[largo]).unwrap().texto, largo);
        assert_eq!(d.renglon(0, 1, &[largo]).unwrap().texto, "Otra");
    }

    #[test]
    fn la_distancia_entre_nombres() {
        assert_eq!(distancia(b"guardar", b"guradar"), Some(2));
        assert_eq!(distancia(b"", b"abc"), Some(3));
        assert_eq!(parecido("guradar", &["guardar", "abrir"]), Some("guardar"));
        assert_eq!(parecido("xyz", &["guardar"]), None);
    }

    /// Un divisor de 600 × 300 con la raya a 200 y `minimo` por lado, un panel en cada lado y
    /// un botón de 100 en el de la derecha.
    fn partido(minimo: i64) -> Relaciones<8, 8> {
        let mut r = Relaciones::nueva();
        r.agregar(widget::DIVISOR, "", Lugar::En([q(0), q(0), q(600), q(300)]), "").unwrap();
        r.rango(q(minimo), q(1_000_000)).unwrap();
        r.valor(q(200)).unwrap();
        r.agregar(widget::PANEL, "Árbol", Lugar::Lado { de: 0, lado: 0 }, "").unwrap();
        r.agregar(widget::PANEL, "Editor", Lugar::Lado { de: 0, lado: 1 }, "").unwrap();
        r.agregar(widget::BOTON, "Correr", Lugar::Dentro { de: 2, ancho: q(100), alto: q(30) }, "").unwrap();
        r
    }

    #[test]
    fn lo_de_los_lados_sigue_a_la_raya() {
        let r = partido(150);
        let mut ts: [TensorWidget; 8] = core::array::from_fn(|_| TensorWidget::nuevo());
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        assert_eq!(d.lugar(1), Some([0, 0, 200, 300]));
        assert_eq!(d.lugar(2), Some([206, 0, 394, 300]));
        assert_eq!(d.lugar(3).unwrap()[0], 206 + RELLENO);
        // Se toma la raya y se la lleva 100 a la derecha: al final de la misma vuelta, los
        // paneles y el botón ya están en su nuevo lugar.
        d.vuelta(&Entrada::en(203, 150, Suceso::Clic), 0);
        d.vuelta(&Entrada::en(303, 150, Suceso::Movio), 0);
        assert_eq!(d.partir_divisor(0).unwrap()[0], [0, 0, 300, 300]);
        assert_eq!(d.lugar(1), Some([0, 0, 300, 300]));
        assert_eq!(d.lugar(2), Some([306, 0, 294, 300]));
        assert_eq!(d.lugar(3).unwrap()[0], 306 + RELLENO);
        // Más allá del mínimo del otro lado no va: el botón sigue entrando.
        d.vuelta(&Entrada::en(900, 150, Suceso::Movio), 0);
        d.vuelta(&Entrada::en(900, 150, Suceso::Suelto), 0);
        assert_eq!(d.lugar(2), Some([450, 0, 150, 300]));
        assert_eq!(d.lugar(3).unwrap()[0], 450 + RELLENO);
        // Un clic en el botón es del botón.
        d.vuelta(&Entrada::en(470, 20, Suceso::Clic), 0);
        assert_ne!(d.tensor(3).unwrap().bits(c0::ESTADO) & estado::TOMADO, 0);
    }

    #[test]
    fn lo_que_no_entra_en_un_lado_se_dice_al_cargar() {
        // Con 40 por lado, el botón de 100 no entra cuando la raya va a la derecha del todo:
        // se dice al cargar, aunque con la raya donde arranca entre.
        let r = partido(40);
        let mut ts: [TensorWidget; 8] = core::array::from_fn(|_| TensorWidget::nuevo());
        let Err(e) = Director::cargar(&r, &app(), &mut ts) else { panic!("el botón no entra con la raya en la punta") };
        assert_eq!((e.tipo, e.entidad, e.nombre), (TipoError::NoEntraAdentro, 3, "Correr"));
        assert_eq!(e.tiene, 2 * RELLENO as usize + 100 - 40);
        // Con 120, justo.
        let r = partido(120);
        let mut ts: [TensorWidget; 8] = core::array::from_fn(|_| TensorWidget::nuevo());
        let d = Director::cargar(&r, &app(), &mut ts).unwrap();
        assert_eq!(d.lugar(1), Some([0, 0, 200, 300]), "probarlo lo deja como estaba");
    }

    #[test]
    fn un_divisor_adentro_de_otro() {
        let mut r: Relaciones<8, 8> = Relaciones::nueva();
        r.agregar(widget::DIVISOR, "", Lugar::En([q(0), q(0), q(600), q(400)]), "").unwrap();
        r.valor(q(200)).unwrap();
        r.agregar(widget::DIVISOR, "", Lugar::Lado { de: 0, lado: 1 }, "").unwrap();
        r.variante(rustgraph_catalogo::variante::HORIZONTAL).unwrap();
        r.valor(q(300)).unwrap();
        r.agregar(widget::PANEL, "Terminal", Lugar::Lado { de: 1, lado: 1 }, "").unwrap();
        let mut ts: [TensorWidget; 8] = core::array::from_fn(|_| TensorWidget::nuevo());
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        assert_eq!(d.lugar(1), Some([206, 0, 394, 400]));
        assert_eq!(d.lugar(2), Some([206, 306, 394, 94]));
        // La raya de afuera, 50 a la izquierda: el de adentro y su panel se agrandan.
        d.vuelta(&Entrada::en(203, 100, Suceso::Clic), 0);
        d.vuelta(&Entrada::en(153, 100, Suceso::Movio), 0);
        assert_eq!(d.lugar(2), Some([156, 306, 444, 94]));
        d.vuelta(&Entrada::en(153, 100, Suceso::Suelto), 0);
        // La de adentro, 100 arriba.
        d.vuelta(&Entrada::en(300, 303, Suceso::Clic), 0);
        d.vuelta(&Entrada::en(300, 203, Suceso::Movio), 0);
        assert_eq!(d.lugar(2), Some([156, 206, 444, 194]));
    }

    #[test]
    fn los_lados_son_de_un_divisor() {
        let mut r: Relaciones<8, 8> = Relaciones::nueva();
        r.agregar(widget::PANEL, "", Lugar::En([q(0), q(0), q(600), q(300)]), "").unwrap();
        assert_eq!(r.agregar(widget::BOTON, "", Lugar::Lado { de: 0, lado: 0 }, ""), Err(ErrorRelacion::NoEsDivisor));
        r.agregar(widget::DIVISOR, "", Lugar::En([q(0), q(0), q(600), q(300)]), "").unwrap();
        assert_eq!(r.agregar(widget::BOTON, "", Lugar::Lado { de: 1, lado: 2 }, ""), Err(ErrorRelacion::LadoFuera));
        assert_eq!(r.agregar(widget::BOTON, "", Lugar::Lado { de: 5, lado: 0 }, ""), Err(ErrorRelacion::ContenedorDesconocido(5)));
        assert_eq!(r.agregar(widget::BOTON, "", Lugar::Dentro { de: 1, ancho: q(0), alto: q(0) }, ""), Err(ErrorRelacion::NoApila));
    }

    #[test]
    fn el_que_tomo_el_clic_tiene_el_raton_hasta_soltar() {
        // Un deslizador y, encima (declarado después), un botón por donde pasa el arrastre.
        let mut r: Relaciones<4, 0> = Relaciones::nueva();
        r.agregar(widget::DESLIZADOR, "", Lugar::En([q(0), q(100), q(400), q(40)]), "").unwrap();
        r.rango(q(0), q(100)).unwrap();
        r.agregar(widget::BOTON, "Correr", Lugar::En([q(250), q(90), q(100), q(60)]), "preguntar").unwrap();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        let riel = d.tensor(0).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        d.vuelta(&Entrada::en(riel[0] + 10, 120, Suceso::Movio), 0);
        d.vuelta(&Entrada::en(riel[0] + 10, 120, Suceso::Clic), 0);
        let antes = d.valor(0).unwrap();
        // Arrastrado por encima del botón: el valor sigue al puntero y el botón no se entera.
        let s = d.vuelta(&Entrada::en(300, 120, Suceso::Movio), 0);
        assert!(s.tomado && d.valor(0).unwrap() > antes);
        assert_eq!(d.tensor(1).unwrap().bits(c0::ESTADO) & estado::ENCIMA, 0);
        let s = d.vuelta(&Entrada::en(300, 120, Suceso::Suelto), 0);
        assert!(s.funciones().is_empty(), "soltar encima del botón no lo toca");
        // Suelto el botón del ratón, el botón vuelve a ver: clic y soltar lo tocan.
        d.vuelta(&Entrada::en(300, 120, Suceso::Clic), 0);
        let s = d.vuelta(&Entrada::en(300, 120, Suceso::Suelto), 0);
        assert_eq!(s.funciones(), &[0]);
    }

    #[test]
    fn el_campo_y_el_que_pide_escriben_con_acentos() {
        use rustgraph_teclado::{Distribucion, Teclado};
        let mut r: Relaciones<4, 2> = Relaciones::nueva();
        r.agregar(widget::CAMPO, "Nombre", Lugar::En([q(0), q(0), q(300), q(34)]), "").unwrap();
        r.agregar(widget::PEDIR, "Renombrar", Lugar::En([q(0), q(0), q(800), q(600)]), "").unwrap();
        r.opcion(Opcion::nueva("Aceptar", "preguntar")).unwrap();
        r.opcion(Opcion::nueva("Cancelar", "")).unwrap();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        let lat = Teclado::nuevo(Distribucion::Latinoamerica);
        let tecla = |d: &mut Director<&mut [TensorWidget; 4], 4, 2>, k: u32| d.vuelta(&Entrada::en(5, 5, Suceso::Tecla(k)).con_teclado(lat), 0);
        // El campo: tecla muerta + a, y la ñ.
        assert!(d.enfocar(0));
        for k in [26, 30, 39] {
            assert!(tecla(&mut d, k).tomado);
        }
        assert_eq!(d.campo(0).unwrap().texto(), "áñ");
        // La muerta que espera queda guardada en el tensor entre vueltas.
        tecla(&mut d, 26);
        tecla(&mut d, 24);
        assert_eq!(d.campo(0).unwrap().texto(), "áñó");
        // El diálogo que pide un texto: con eñe; lo escrito reemplaza lo elegido.
        d.pedir_texto(1, "El nombre nuevo:", "piñón.rs").unwrap();
        assert_eq!(d.campo(1).unwrap().texto(), "piñón.rs");
        for k in [26, 18] {
            tecla(&mut d, k);
        }
        assert_eq!(d.campo(1).unwrap().texto(), "é");
        assert_eq!(tecla(&mut d, codigo::ENTER).funciones(), &[0]);
    }

    #[test]
    fn la_app_mueve_lo_de_lugar_fijo_y_lo_de_adentro_lo_sigue() {
        let mut r: Relaciones<4, 0> = Relaciones::nueva();
        r.agregar(widget::PANEL, "", Lugar::En([q(0), q(0), q(300), q(200)]), "").unwrap();
        r.agregar(widget::BOTON, "Ir", Lugar::Dentro { de: 0, ancho: q(0), alto: q(0) }, "preguntar").unwrap();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        let [bx, by, bw, bh] = d.lugar(1).unwrap();
        assert!(d.poner_lugar(0, [q(100), q(50), q(400), q(300)]).is_ok());
        assert_eq!(d.lugar(0), Some([100, 50, 400, 300]));
        assert_eq!(d.lugar(1), Some([bx + 100, by + 50, bw, bh]));
        // Se lo toca donde quedó.
        d.vuelta(&Entrada::en(bx + 105, by + 55, Suceso::Clic), 0);
        assert_eq!(d.vuelta(&Entrada::en(bx + 105, by + 55, Suceso::Suelto), 0).funciones(), &[0]);
        // El foco se le saca a todos.
        assert!(d.enfocar(1) && d.tiene_foco(1));
        d.sin_foco();
        assert!(!d.tiene_foco(1));
        // Lo de adentro lo coloca el director.
        assert_eq!(d.poner_lugar(1, [q(0), q(0), q(10), q(10)]).map_err(|e| e.tipo), Err(TipoError::NoEsFijo));
        assert_eq!(d.poner_lugar(9, [q(0), q(0), q(10), q(10)]).map_err(|e| e.tipo), Err(TipoError::NoEsFijo));
        // Si el botón ya no entra, lo dice y queda todo donde estaba.
        assert_eq!(d.poner_lugar(0, [q(0), q(0), q(20), q(20)]).map_err(|e| e.tipo), Err(TipoError::NoEntraAdentro));
        assert_eq!(d.lugar(0), Some([100, 50, 400, 300]));
        assert_eq!(d.lugar(1), Some([bx + 100, by + 50, bw, bh]));
    }

    #[test]
    fn girado_o_agrandado_se_toca_donde_se_ve() {
        use motor::q64::{Cuaternion, Vector3};
        let mut r: Relaciones<4, 0> = Relaciones::nueva();
        r.agregar(widget::BOTON, "Correr", Lugar::En([q(100), q(100), q(100), q(40)]), "preguntar").unwrap();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        let encima = |d: &mut Director<&mut [TensorWidget; 4], 4, 0>, x, y| {
            d.vuelta(&Entrada::en(x, y, Suceso::Movio), 0);
            d.tensor(0).unwrap().bits(c0::ESTADO) & estado::ENCIMA != 0
        };
        assert!(encima(&mut d, 110, 120) && !encima(&mut d, 150, 80));
        // Girado 90° alrededor de su centro (150, 120): ahora va de 130 a 170 y de 70 a 170.
        let giro = Cuaternion::desde_eje_angulo(Vector3::new(Q64::CERO, Q64::CERO, Q64::UNO), Q64::PI_2);
        assert!(d.transformar(0, (Q64::CERO, Q64::CERO), giro, Q64::UNO));
        assert!(encima(&mut d, 150, 80), "arriba, donde se lo ve girado");
        assert!(!encima(&mut d, 110, 120), "a la izquierda ya no está");
        // El clic donde se lo ve lo toca.
        d.vuelta(&Entrada::en(150, 160, Suceso::Clic), 0);
        let s = d.vuelta(&Entrada::en(150, 160, Suceso::Suelto), 0);
        assert_eq!(s.funciones(), &[0]);
        // Al doble y corrido 200 a la derecha: de 250 a 450 y de 80 a 160.
        assert!(d.transformar(0, (q(200), Q64::CERO), Cuaternion::IDENTIDAD, q(2)));
        assert!(encima(&mut d, 260, 85) && encima(&mut d, 440, 155) && !encima(&mut d, 150, 120));
        // Sin escala no se puede; una entidad que no existe, tampoco.
        assert!(!d.transformar(0, (Q64::CERO, Q64::CERO), Cuaternion::IDENTIDAD, Q64::CERO));
        assert!(!d.transformar(9, (Q64::CERO, Q64::CERO), Cuaternion::IDENTIDAD, Q64::UNO));
        // De vuelta como era.
        assert!(d.transformar(0, (Q64::CERO, Q64::CERO), Cuaternion::IDENTIDAD, Q64::UNO));
        assert!(encima(&mut d, 110, 120) && !crate::transformacion::transformado(d.tensor(0).unwrap()));
    }

    /// `desde(x, y)`: sin ancho ni alto, el widget mide lo que mide su texto (el botón, con su
    /// relleno); con `en(x, y, ancho, alto)`, el que se dio.
    #[test]
    fn desde_mide_el_texto() {
        use crate::encadenar::{desde, en};
        static R: Relaciones<3, 0> = Relaciones::nueva()
            .etiqueta("Hola, mundo", desde(40, 40))
            .boton("Salir", desde(40, 90), "")
            .boton("Fijo", en(40, 140, 200, 50), "");
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(640), q(480)] };
        let d = Director::cargar(&R, &app, [TensorWidget::nuevo(), TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
        let [x, y, w, h] = d.lugar(0).unwrap();
        assert_eq!((x, y), (40, 40));
        assert_eq!(w, rustgraph_texto::ancho_texto_con("Hola, mundo", &rustgraph_texto::Fuente::NORMAL) as i64, "la etiqueta, del ancho de su texto");
        assert!(h > 0);
        let b = d.lugar(1).unwrap();
        assert_eq!(b[2], rustgraph_texto::ancho_texto_con("Salir", &rustgraph_texto::Fuente::NEGRITA) as i64 + 2 * medida::RELLENO, "el botón, su texto más el relleno");
        assert_eq!(d.lugar(2).unwrap(), [40, 140, 200, 50], "con en(...), el tamaño dado");
    }
}
