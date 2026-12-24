//! Los widgets (catálogo Widgets): cada palabra del dialecto con su carcasa. Lo que enciende,
//! qué nodo de lógica usa y si lleva opciones debajo. Un widget nunca cambia: veinte cajas son
//! una sola fila de acá; lo que cambia entre ellas vive en Relaciones.

use crate::tensor::MAX_RENGLONES;
use rustgraph_catalogo::{capa, logica, widget};

/// La carcasa de un widget.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DefWidget {
    pub numero: u8,
    /// Su nodo de lógica.
    pub logica: u8,
    /// Las capas que enciende al nacer (bit n = la capa n). El bit 7 (a la vista) lo pone su
    /// lógica: la caja nace escondida.
    pub activas: u8,
    /// Cuántas opciones puede llevar debajo (0 = ninguna).
    pub max_opciones: i64,
    /// Nace a la vista (el director le pone el bit `VIVO` al cargar). La caja no: aparece.
    pub nace_vivo: bool,
    /// Puede tener el foco (Tab lo recorre).
    pub enfocable: bool,
    /// Si lleva un valor (en su capa Contenido) y entre qué números.
    pub valor: Valor,
    /// Su tamaño cuando se apila adentro de un panel o una ventana sin decir el suyo: ancho y
    /// alto en píxeles.
    pub tamano: [i64; 2],
    /// Si lleva otros widgets adentro, y cómo los acomoda.
    pub contenedor: Contenedor,
}

/// Cómo acomoda un widget lo que lleva adentro.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Contenedor {
    /// No lleva nada adentro.
    No,
    /// Los apila de arriba abajo, cada uno con su alto, desde `arriba` píxeles (la cabecera de
    /// la ventana) y con [`RELLENO`] alrededor y entre ellos.
    Pila { arriba: i64 },
    /// Cada uno en su celda: filas y columnas iguales, con [`RELLENO`] entre ellas.
    Grilla,
    /// Uno al lado del otro, de izquierda a derecha, con `entre` píxeles entre uno y otro,
    /// desde `izquierda` píxeles del borde y `arriba` del de arriba; a lo alto ocupan todo menos
    /// `arriba` arriba y abajo (los títulos de la barra de menú, los botones de herramientas).
    Fila { izquierda: i64, arriba: i64, entre: i64 },
    /// Partido en dos zonas por una raya (el divisor): en cada una va un widget, que la ocupa
    /// entera (`Lugar::Lado`).
    Partido,
    /// Uno debajo del otro, a lo ancho de la columna, desde `arriba` píxeles y con `entre`
    /// entre uno y otro (la columna de botones chicos de la cinta; desde la versión 17).
    Columna { arriba: i64, entre: i64 },
}

/// El relleno de los contenedores: entre el borde y lo de adentro, y entre uno y otro.
pub const RELLENO: i64 = 10;
/// El alto de la cabecera de la ventana.
pub const ALTO_CABECERA: i64 = 46;
/// El alto de la barra de menú.
pub const ALTO_BARRA: i64 = 44;

/// El valor de un widget.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Valor {
    /// No lleva valor (la caja, el botón, la etiqueta).
    Sin,
    /// Lleva un valor entre estos dos, siempre los mismos (la casilla: 0 o 1).
    Fijo { min: i64, max: i64 },
    /// Lleva un valor; el rango es este si la fila no dice otro (el deslizador).
    Libre { min: i64, max: i64 },
    /// Su valor es el número de la opción elegida: de 0 a la última (la desplegable).
    Renglon,
}

const fn bit(n: u8) -> u8 {
    1 << n
}

/// Los widgets, en el orden del catálogo.
pub const WIDGETS: [DefWidget; 37] = [
    DefWidget {
        numero: widget::CAJA,
        logica: logica::CAJA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE) | bit(capa::RESALTADO),
        max_opciones: MAX_RENGLONES,
        nace_vivo: false,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [0, 0],
        contenedor: Contenedor::No,
    },
    // El botón: el relleno y el texto (Contenido), la sombra, el borde y el anillo del foco
    // (Borde) y el resplandor (Brillo). No lleva opciones: su texto y su destino son los de su fila.
    DefWidget {
        numero: widget::BOTON,
        logica: logica::BOTON,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE) | bit(capa::BRILLO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: true,
        valor: Valor::Sin,
        tamano: [100, 40],
        contenedor: Contenedor::No,
    },
    // La etiqueta: solo su texto (Contenido).
    DefWidget {
        numero: widget::ETIQUETA,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [200, 16],
        contenedor: Contenedor::No,
    },
    // La casilla: el relleno, la tilde y el texto (Contenido); el contorno del cuadrito y el
    // anillo del foco (Borde). Su valor: 0 sin marcar, 1 marcada.
    DefWidget {
        numero: widget::CASILLA,
        logica: logica::CASILLA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::BORDE),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: true,
        valor: Valor::Fijo { min: 0, max: 1 },
        tamano: [20, 20],
        contenedor: Contenedor::No,
    },
    // El deslizador: el riel, el tramo recorrido, el pomo y los textos (Contenido); la sombra
    // del pomo (Sombra); su contorno y el anillo del foco (Borde). De 0 a 100 si no dice otro.
    DefWidget {
        numero: widget::DESLIZADOR,
        logica: logica::DESLIZADOR,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: true,
        valor: Valor::Libre { min: 0, max: 100 },
        tamano: [150, 24],
        contenedor: Contenedor::No,
    },
    // La desplegable: la cabeza (como un botón), la lista y sus textos (Contenido); la sombra
    // de la lista (Sombra); su contorno y el anillo del foco (Borde); el renglón bajo el
    // puntero (Resaltado). Sus opciones van debajo; su valor es la elegida.
    DefWidget {
        numero: widget::DESPLEGABLE,
        logica: logica::DESPLEGABLE,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE) | bit(capa::RESALTADO),
        max_opciones: MAX_RENGLONES,
        nace_vivo: true,
        enfocable: true,
        valor: Valor::Renglon,
        tamano: [150, 30],
        contenedor: Contenedor::No,
    },
    // El menú: las mismas capas; cada opción lleva a su función.
    DefWidget {
        numero: widget::MENU,
        logica: logica::MENU,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE) | bit(capa::RESALTADO),
        max_opciones: MAX_RENGLONES,
        nace_vivo: true,
        enfocable: true,
        valor: Valor::Sin,
        tamano: [100, 30],
        contenedor: Contenedor::No,
    },
    // El panel: su sombra (Sombra), el fondo (Contenido) y el contorno fino (Borde). Lo que va
    // adentro se apila.
    DefWidget {
        numero: widget::PANEL,
        logica: logica::FONDO,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [200, 100],
        contenedor: Contenedor::Pila { arriba: 0 },
    },
    // La ventana: su sombra (Sombra); la cabecera, el cuerpo, el título y el botón de cerrar
    // (Contenido); el contorno y la raya bajo la cabecera (Borde). Lo de adentro se apila
    // debajo de la cabecera.
    DefWidget {
        numero: widget::VENTANA,
        logica: logica::VENTANA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [300, 200],
        contenedor: Contenedor::Pila { arriba: ALTO_CABECERA },
    },
    // La grilla: las capas del panel; lo de adentro, cada uno en su celda.
    DefWidget {
        numero: widget::GRILLA,
        logica: logica::FONDO,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [200, 100],
        contenedor: Contenedor::Grilla,
    },
    // El desplazable: las capas del panel y la barra (Contenido). Su valor es cuánto se corrió:
    // de 0 a lo que se puede correr (el rango lo da la fila).
    DefWidget {
        numero: widget::DESPLAZABLE,
        logica: logica::DESPLAZABLE,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Libre { min: 0, max: 0 },
        tamano: [200, 100],
        contenedor: Contenedor::No,
    },
    // El menú contextual: la caja de los menús (Sombra, Contenido, Borde) y el renglón bajo el
    // puntero (Resaltado). Nace escondido: aparece con el clic derecho. Su tamaño lo calcula el
    // director con sus opciones.
    DefWidget {
        numero: widget::CONTEXTUAL,
        logica: logica::CONTEXTUAL,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE) | bit(capa::RESALTADO),
        max_opciones: MAX_RENGLONES,
        nace_vivo: false,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [0, 0],
        contenedor: Contenedor::No,
    },
    // La barra de menú: su fondo, del color de la cabecera (Contenido), y la raya de abajo
    // (Borde). Los títulos van adentro, en fila. Comparte el nodo de la etiqueta: no hace nada.
    DefWidget {
        numero: widget::BARRA,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::BORDE),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [400, ALTO_BARRA],
        contenedor: Contenedor::Fila { izquierda: 4, arriba: 3, entre: 0 },
    },
    // La barra de herramientas: su fondo (Contenido) y la raya de abajo (Borde). Los botones van
    // adentro, en fila, con 2 píxeles entre uno y otro. Comparte el nodo de la etiqueta.
    DefWidget {
        numero: widget::HERRAMIENTAS,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::BORDE),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [400, ALTO_BARRA],
        contenedor: Contenedor::Fila { izquierda: 6, arriba: 4, entre: 2 },
    },
    // Un botón con ícono: el ícono y su ayuda al pasar el puntero (Contenido); el fondo según
    // su estado: encima, hundido o alternado (Resaltado). Se toca como el botón: comparte su
    // nodo; apagado no se hunde ni avisa.
    DefWidget {
        numero: widget::HERRAMIENTA,
        logica: logica::BOTON,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::RESALTADO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [36, 36],
        contenedor: Contenedor::No,
    },
    // La raya que separa dos grupos de herramientas (Contenido). No hace nada.
    DefWidget {
        numero: widget::SEPARADOR,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [11, 36],
        contenedor: Contenedor::No,
    },
    // Un título de la barra: su texto (Contenido), resaltado si está abierto o con el puntero
    // encima (Resaltado); su lista, la caja de los menús (Sombra, Contenido, Borde) con la orden
    // bajo el puntero (Resaltado). Su ancho sale del texto.
    DefWidget {
        numero: widget::TITULO,
        logica: logica::TITULO,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE) | bit(capa::RESALTADO),
        max_opciones: MAX_RENGLONES,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [0, 0],
        contenedor: Contenedor::No,
    },
    // Las pestañas: el fondo, las pestañas con su título, la elegida con la raya del acento, la
    // «×» o el punto de «sin guardar» y las flechas (Contenido); las rayas entre pestañas y la
    // de abajo (Borde); la pestaña y la «×» bajo el puntero (Resaltado). Los títulos los da la
    // app con `poner_renglones`.
    DefWidget {
        numero: widget::PESTANAS,
        logica: logica::PESTANAS,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::BORDE) | bit(capa::RESALTADO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [600, crate::pestanas::ALTO_PESTANAS],
        contenedor: Contenedor::No,
    },
    // La lista: el fondo, la fila elegida (del color de la selección con el foco, tenue sin
    // él), los textos y la barrita que dice cuánto se corrió (Contenido); la fila bajo el
    // puntero (Resaltado). Las filas las da la app.
    DefWidget {
        numero: widget::LISTA,
        logica: logica::LISTA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::RESALTADO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: true,
        valor: Valor::Sin,
        tamano: [200, 5 * crate::lista::ALTO_FILA],
        contenedor: Contenedor::No,
    },
    // El árbol: como la lista (el fondo, las filas y la barra en el Contenido; la fila bajo el
    // puntero en el Resaltado), con la sangría, el triángulo y el ícono de cada nodo. Las
    // filas que se ven las da la app; van en la Reserva, que no se dibuja.
    DefWidget {
        numero: widget::ARBOL,
        logica: logica::ARBOL,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::RESALTADO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: true,
        valor: Valor::Sin,
        tamano: [200, 8 * crate::arbol::ALTO_FILA],
        contenedor: Contenedor::No,
    },
    // El diálogo: su lugar es donde se centra (casi siempre la pantalla entera), que se
    // oscurece (Sombra, con la sombra de la caja); la caja, el ícono, el título, el texto y los
    // botones (Contenido); el contorno (Borde); el botón y la «×» bajo el puntero (Resaltado).
    // Nace escondido: lo abre la app con abrir_dialogo. Sus botones son sus opciones.
    DefWidget {
        numero: widget::DIALOGO,
        logica: logica::DIALOGO,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE) | bit(capa::RESALTADO),
        max_opciones: crate::dialogo::MAX_BOTONES as i64,
        nace_vivo: false,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [crate::dialogo::ANCHO, 200],
        contenedor: Contenedor::No,
    },
    // El campo de texto: la caja con su anillo de foco, el texto, la selección, el cursor y el
    // marcador (su etiqueta) van juntos en el Contenido (el campo de siempre los pinta en dos
    // pases por píxel). El texto va en la Reserva, que no se dibuja.
    DefWidget {
        numero: widget::CAMPO,
        logica: logica::CAMPO,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: true,
        valor: Valor::Sin,
        tamano: [240, 34],
        contenedor: Contenedor::No,
    },
    // El diálogo que pide un texto: el diálogo, con su campo en el Contenido (entre el texto y
    // los botones) y lo escrito en la Reserva, como el campo de texto.
    DefWidget {
        numero: widget::PEDIR,
        logica: logica::PEDIR,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE) | bit(capa::RESALTADO),
        max_opciones: crate::dialogo::MAX_BOTONES as i64,
        nace_vivo: false,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [crate::dialogo::ANCHO, 240],
        contenedor: Contenedor::No,
    },
    // El progreso: la barra y el tramo hecho (Contenido). No hace nada con el ratón: lleva el
    // nodo de la etiqueta. De 0 a 100 si no dice otro; su valor lo pone la app.
    DefWidget {
        numero: widget::PROGRESO,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Libre { min: 0, max: 100 },
        tamano: [200, 8],
        contenedor: Contenedor::No,
    },
    // El divisor: la raya entre las dos zonas de su lugar (Contenido). Su valor es el tamaño de
    // la primera; el mínimo, lo menos que mide cada una (40 si no dice otro).
    DefWidget {
        numero: widget::DIVISOR,
        logica: logica::DIVISOR,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Libre { min: 40, max: 1_000_000 },
        tamano: [400, 300],
        contenedor: Contenedor::Partido,
    },
    // El globo: el cartelito con su etiqueta (Contenido), que se dibuja al final del cuadro
    // cuando el puntero se queda quieto sobre su lugar.
    DefWidget {
        numero: widget::GLOBO,
        logica: logica::GLOBO,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [100, 30],
        contenedor: Contenedor::No,
    },
    // La vista: su contenido lo dibuja su módulo (el editor, la terminal), en el Contenido.
    DefWidget {
        numero: widget::VISTA,
        logica: logica::VISTA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: true,
        valor: Valor::Sin,
        tamano: [400, 300],
        contenedor: Contenedor::No,
    },
    // El diálogo de archivos: una vista que nace escondida y, abierta, tapa todo. Su contenido
    // (la caja, los lugares, la lista, el nombre) lo dibuja su módulo, al final del cuadro.
    DefWidget {
        numero: widget::ARCHIVOS,
        logica: logica::ARCHIVOS,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: 0,
        nace_vivo: false,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [720, 480],
        contenedor: Contenedor::No,
    },
    // El campo de una línea: su texto (UTF-8) en la Reserva, el cursor y el modo en el
    // Contenido; su etiqueta es lo que se ve con el campo vacío.
    DefWidget {
        numero: widget::LINEA,
        logica: logica::LINEA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: true,
        valor: Valor::Sin,
        tamano: [240, 34],
        contenedor: Contenedor::No,
    },
    // La columna: no se ve; acomoda lo de adentro uno debajo del otro, con 1 píxel entre uno y
    // otro, y mide lo que su más ancho. Comparte el nodo de la etiqueta.
    DefWidget {
        numero: widget::COLUMNA,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [0, 0],
        contenedor: Contenedor::Columna { arriba: 0, entre: 1 },
    },
    // La familia «mostrar un valor»: solo muestran; no hacen nada con el ratón (el nodo de la
    // etiqueta). Su valor lo pone la app (`r.valor_de("x")` en la puerta de entrada, o
    // `Director::poner_valor`); el rango, `r.rango(…)`.
    //
    // El medidor de arco: el arco apagado y el tramo hecho (Contenido), y el resplandor del
    // tramo (Brillo, que el tema puede apagar). De 0 a 100 si no dice otro.
    DefWidget {
        numero: widget::MEDIDOR,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::BRILLO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Libre { min: 0, max: 100 },
        tamano: [140, 140],
        contenedor: Contenedor::No,
    },
    // La barra de nivel: la columna y lo lleno (Contenido). De 0 a 100 si no dice otro.
    DefWidget {
        numero: widget::NIVEL,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Libre { min: 0, max: 100 },
        tamano: [24, 120],
        contenedor: Contenedor::No,
    },
    // El indicador: la luz y la etiqueta (Contenido), y el resplandor de la luz encendida
    // (Brillo). Siempre de 0 a 2: apagada, encendida, en falla.
    DefWidget {
        numero: widget::INDICADOR,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::BRILLO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Fijo { min: 0, max: 2 },
        tamano: [120, 20],
        contenedor: Contenedor::No,
    },
    // El vúmetro: la escala, sus rayas y la aguja (Contenido). De 0 a 100 si no dice otro.
    DefWidget {
        numero: widget::VUMETRO,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Libre { min: 0, max: 100 },
        tamano: [180, 110],
        contenedor: Contenedor::No,
    },
    // El gráfico que corre: la cara, las rayas, la línea y el número de ahora (Contenido), y el
    // velo bajo la línea (Brillo, que el tema puede apagar). Su valor es el último que llegó;
    // la línea de los de antes la da quien lo dibuja (`Renglones::serie`).
    DefWidget {
        numero: widget::GRAFICO,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::BRILLO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Libre { min: 0, max: 100 },
        tamano: [240, 120],
        contenedor: Contenedor::No,
    },
    // La dona: el anillo partido en porciones y, al lado, sus nombres con el por ciento
    // (Contenido). Cada porción es una opción; lo que vale va en el tensor (`cn::PARTES`).
    DefWidget {
        numero: widget::DONA,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO),
        max_opciones: crate::tensor::MAX_PARTES as i64,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [260, 120],
        contenedor: Contenedor::No,
    },
    // El brazo: los eslabones y la herramienta (Contenido), su sombra en el piso (Sombra) y el
    // anillo con el ángulo de cada articulación (Resaltado; el tema de CNC lo puede apagar).
    // Cada articulación es una opción; su ángulo, en grados, va en el tensor (`cn::PARTES`).
    DefWidget {
        numero: widget::BRAZO,
        logica: logica::ETIQUETA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::RESALTADO),
        max_opciones: crate::tensor::MAX_PARTES as i64,
        nace_vivo: true,
        enfocable: false,
        valor: Valor::Sin,
        tamano: [420, 360],
        contenedor: Contenedor::No,
    },
];

/// La carcasa de un número (`None` si no existe).
pub const fn def(numero: u8) -> Option<DefWidget> {
    let mut i = 0;
    while i < WIDGETS.len() {
        if WIDGETS[i].numero == numero {
            return Some(WIDGETS[i]);
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodos::nodo;
    use rustgraph_catalogo::WIDGETS as CATALOGO;

    #[test]
    fn cada_widget_del_catalogo_tiene_carcasa_y_nodo() {
        for e in &CATALOGO {
            let w = def(e.numero).unwrap_or_else(|| panic!("«{}» no tiene carcasa", e.nombre));
            assert!(nodo(w.logica).is_some(), "«{}» apunta a un nodo que no existe", e.nombre);
            assert_eq!(w.activas & 0x80, 0, "«{}»: el bit 7 lo pone su lógica", e.nombre);
            assert!(w.max_opciones <= MAX_RENGLONES);
            if let Valor::Fijo { min, max } | Valor::Libre { min, max } = w.valor {
                assert!(min <= max, "«{}»: el rango al revés", e.nombre);
            }
        }
        for w in &WIDGETS {
            assert!(CATALOGO.iter().any(|e| e.numero == w.numero));
        }
    }
}
