//! rustgraph-catalogo: los catálogos de ids de RustGraph, en un solo lugar (La norma, 7 bis,
//! «Cerrado el 2026-12-19»).
//!
//! **Clave = catálogo + número.** Un byte dice el catálogo y otro el número dentro de él. Nadie
//! más define ids de RustGraph: quien necesita uno lo busca acá.
//!
//! Es solo de RustGraph (la gráfica). El tensor del CAM (las piezas) tiene su propia tabla en
//! `modulos/tabla`: comparten la filosofía, el modelo, la regla y el principio, pero son cosas
//! distintas y no se mezclan.
//!
//! **La lógica no vive en el tensor del widget:** está en el catálogo de Lógica (las recetas),
//! y el widget se asocia a ella por su clave. Con la clave se llega a cada operación.
//!
//! - Una clave significa siempre lo mismo. Si un proceso cambia lo que hace, lleva un número
//!   nuevo y el viejo queda como estaba. Si solo se mejora y da lo mismo, conserva su número.
//! - La versión no va en la clave: es una sola, la de todos los catálogos juntos
//!   ([`VERSION`]), y el director la revisa al cargar.
//! - **La entidad del bus no es una clave.** La clave dice qué *es* algo («botón»); la entidad
//!   (7 bits de la cabecera) dice *cuál* es («el botón Guardar de esta ventana»), o sea su fila
//!   en la tabla de Relaciones.
//!
//! Widgets, Funciones, Lógica y Avisos se llenan en los pasos 2 y 3 de «Cómo se construye».
#![no_std]

/// La versión de todos los catálogos juntos. Sube cuando se agrega un número; nunca se cambia
/// lo que un número ya significa.
pub const VERSION: u16 = 28;

/// Los catálogos.
pub mod cat {
    /// Cada palabra del dialecto: caja, botón, deslizador…
    pub const WIDGETS: u8 = 0;
    /// Cada proceso de la interfaz (resaltar, esconder…) y los nodos.
    pub const FUNCIONES: u8 = 1;
    /// Cada nodo de lógica (receta): ante qué aviso, qué funciones, en qué orden.
    pub const LOGICA: u8 = 2;
    /// Las 7 matrices del widget (transformación, contenido, sombra…).
    pub const CAPAS: u8 = 3;
    /// Cada bit del aviso de un widget (tocado, cambió el valor…).
    pub const AVISOS: u8 = 4;
    /// Los íconos que se dibujan (el de un botón de herramientas…; desde la versión 6).
    pub const ICONOS: u8 = 5;
    /// Lo que hace la ventana sin que la app escriba nada: salir, cerrar, aceptar, cancelar
    /// (desde la versión 28).
    pub const ACCIONES: u8 = 6;
}

/// Cantidad de catálogos.
pub const N_CATALOGOS: u8 = 7;

/// Una clave: catálogo (byte alto) y número (byte bajo).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Clave(u16);

impl Clave {
    /// La clave del número `numero` del catálogo `catalogo` (no revisa que exista: eso lo
    /// dice [`nombre`]).
    pub const fn nueva(catalogo: u8, numero: u8) -> Clave {
        Clave(((catalogo as u16) << 8) | numero as u16)
    }

    pub const fn catalogo(self) -> u8 {
        (self.0 >> 8) as u8
    }

    pub const fn numero(self) -> u8 {
        self.0 as u8
    }

    /// Los 16 bits tal como se guardan.
    pub const fn bits(self) -> u16 {
        self.0
    }

    pub const fn de_bits(bits: u16) -> Clave {
        Clave(bits)
    }
}

/// Una fila de un catálogo: su número y su nombre (el del dialecto).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Entrada {
    pub numero: u8,
    pub nombre: &'static str,
}

const fn entrada(numero: u8, nombre: &'static str) -> Entrada {
    Entrada { numero, nombre }
}

/// Las capas del widget: el número es el índice en el tensor del widget, el campo matriz de la
/// cabecera del bus (3 bits) y el bit en el byte de activación (7 señales + 1 de control).
pub mod capa {
    /// Posición, rotación (cuaternión) y escala: 4×4 fija.
    pub const TRANSFORMACION: u8 = 0;
    /// Lo que el widget es: fondo, texto, ícono.
    pub const CONTENIDO: u8 = 1;
    /// Sombra debajo del contenido.
    pub const SOMBRA: u8 = 2;
    /// Borde o contorno.
    pub const BORDE: u8 = 3;
    /// Resaltado al pasar o apretar.
    pub const RESALTADO: u8 = 4;
    /// Brillo o reflejo encima de todo.
    pub const BRILLO: u8 = 5;
    /// Libre para lo que haga falta después.
    pub const RESERVA: u8 = 6;
    /// Cantidad: una por señal del byte de activación.
    pub const N: usize = 7;
}

/// El catálogo de las capas; el índice es el número.
pub const CAPAS: [Entrada; capa::N] = [
    entrada(capa::TRANSFORMACION, "Transformación"),
    entrada(capa::CONTENIDO, "Contenido"),
    entrada(capa::SOMBRA, "Sombra"),
    entrada(capa::BORDE, "Borde"),
    entrada(capa::RESALTADO, "Resaltado"),
    entrada(capa::BRILLO, "Brillo"),
    entrada(capa::RESERVA, "Reserva"),
];

/// Las funciones de la interfaz: un número, un proceso. Todas con la misma firma (leen las
/// casillas del widget y lo que trajo el bus en la vuelta; dejan su resultado en casillas). El
/// código de cada una está en `rustgraph-logica`.
pub mod funcion {
    /// ¿El puntero está sobre el lugar del widget?
    pub const ENCIMA: u8 = 1;
    /// ¿El puntero está en la zona que lo llama?
    pub const CERCA: u8 = 2;
    /// El suceso es para este widget (que no lo vea nadie más).
    pub const TOMAR: u8 = 3;
    /// Un clic sobre un renglón habilitado: lo elige y avisa «tocado».
    pub const TOCAR: u8 = 4;
    /// Se esconde después de tocar.
    pub const ESCONDER_AL_TOCAR: u8 = 5;
    /// Se esconde con un clic afuera.
    pub const ESCONDER_CLIC_AFUERA: u8 = 6;
    /// Se esconde con Esc.
    pub const ESCONDER_CON_ESC: u8 = 7;
    /// Aparece cuando el puntero llega a la zona que lo llama.
    pub const APARECER_CERCA: u8 = 8;
    /// Se esconde cuando el puntero sale de él y de la zona que lo llama.
    pub const ESCONDER_LEJOS: u8 = 9;
    /// Marca el renglón que está bajo el puntero.
    pub const MARCAR_RENGLON: u8 = 10;
    /// Enciende el resaltado sobre el renglón marcado (si está habilitado).
    pub const RESALTAR_MARCADO: u8 = 11;
    /// El suceso es para este widget si es del ratón sobre él, o Enter con el foco (desde la
    /// versión 2).
    pub const TOMAR_ENCIMA_O_FOCO: u8 = 12;
    /// Un clic encima lo hunde; al soltar, en cualquier lado, se levanta (desde la versión 2).
    pub const PRESIONAR: u8 = 13;
    /// Soltar encima de lo que estaba hundido avisa «tocado» (desde la versión 2).
    pub const TOCAR_AL_SOLTAR: u8 = 14;
    /// Con el foco, Enter avisa «tocado» (desde la versión 2).
    pub const TOCAR_CON_ENTER: u8 = 15;
    /// El suceso es para este widget si es del ratón sobre él (desde la versión 3). Las teclas
    /// las toma la función que las usa.
    pub const TOMAR_ENCIMA: u8 = 16;
    /// Un clic encima, o Espacio con el foco, da vuelta el valor (0 ↔ 1) y avisa «cambió»
    /// (desde la versión 3).
    pub const ALTERNAR: u8 = 17;
    /// Un clic en el riel, o arrastrar lo hundido, pone el valor donde está el puntero; las
    /// flechas con el foco lo mueven un décimo del rango. Avisa «cambió» (desde la versión 3).
    pub const DESLIZAR: u8 = 18;
    /// El suceso es para este widget si es del ratón sobre él o sobre su lista abierta (desde
    /// la versión 3).
    pub const TOMAR_CON_LISTA: u8 = 19;
    /// Un clic sobre un renglón habilitado de la lista abierta lo elige, avisa «tocado» y la
    /// cierra (desde la versión 3).
    pub const ELEGIR_EN_LISTA: u8 = 20;
    /// Un clic encima, o Enter con el foco, abre o cierra la lista; un clic afuera o Esc la
    /// cierran (desde la versión 3).
    pub const ABRIR_Y_CERRAR: u8 = 21;
    /// Con el foco, las flechas de arriba y abajo eligen el renglón de al lado (desde la
    /// versión 3).
    pub const ELEGIR_CON_FLECHAS: u8 = 22;
    /// Lo elegido pasa a ser el valor: en lugar de «tocado», avisa «cambiado» si cambió
    /// (desde la versión 3).
    pub const ELEGIDO_ES_VALOR: u8 = 23;
    /// Con la lista abierta, marca el renglón que está bajo el puntero (desde la versión 3).
    pub const MARCAR_EN_LISTA: u8 = 24;
    /// Con el puntero encima, las flechas de arriba y abajo corren el contenido de a 20 píxeles
    /// y avisan «cambiado» (desde la versión 3).
    pub const DESPLAZAR: u8 = 25;
    /// Un clic sobre la zona de la capa Contenido (el botón de cerrar de la ventana) avisa
    /// «tocado» (desde la versión 3).
    pub const TOCAR_EN_ZONA: u8 = 26;
    /// Un clic derecho en la zona que lo llama: aparece donde está el puntero, sin salirse de
    /// esa zona (desde la versión 4).
    pub const APARECER_EN_EL_PUNTERO: u8 = 27;
    /// A la vista (y, si tiene lista, con la lista abierta), las flechas de arriba y abajo
    /// marcan el renglón habilitado de al lado, y dan la vuelta (desde la versión 4).
    pub const MARCAR_CON_FLECHAS: u8 = 28;
    /// A la vista (y, si tiene lista, con la lista abierta), Enter elige el renglón marcado y
    /// avisa «tocado»; la lista se cierra (desde la versión 4).
    pub const TOCAR_MARCADO_CON_ENTER: u8 = 29;
    /// Cuando el puntero se mueve, marca la pestaña que está bajo el puntero y si el puntero
    /// está sobre su «×» (desde la versión 7).
    pub const MARCAR_PESTANA: u8 = 30;
    /// Un clic en una pestaña la elige y avisa «tocado»; en su «×», avisa «cerrar»; en las
    /// flechas, corre las pestañas de a una (desde la versión 7).
    pub const TOCAR_PESTANA: u8 = 31;
    /// Un clic con el botón del medio en una pestaña avisa «cerrar» (desde la versión 7).
    pub const CERRAR_CON_EL_MEDIO: u8 = 32;
    /// Un clic derecho en una pestaña avisa «menú» (desde la versión 7).
    pub const MENU_DE_LA_PESTANA: u8 = 33;
    /// Arrastrar una pestaña y soltarla sobre otra avisa «movido» (desde la versión 7).
    pub const ARRASTRAR_PESTANA: u8 = 34;
    /// Con el puntero encima, la rueda corre las pestañas (desde la versión 7).
    pub const CORRER_PESTANAS_CON_LA_RUEDA: u8 = 35;
    /// Corre las pestañas lo justo para que la elegida se vea (desde la versión 7).
    pub const TRAER_LA_ELEGIDA: u8 = 36;
    /// Cuando el puntero se mueve, marca la fila que está bajo el puntero (desde la versión 8).
    pub const MARCAR_FILA: u8 = 37;
    /// Un clic adentro le da el foco; uno afuera se lo saca (desde la versión 8).
    pub const ENFOCAR_CON_CLIC: u8 = 38;
    /// Un clic en una fila la elige y avisa «tocado»; dos seguidos en la misma, «abrir» (desde
    /// la versión 8).
    pub const ELEGIR_FILA: u8 = 39;
    /// Un clic derecho adentro avisa «menú», con la fila que está debajo si hay (y la elige;
    /// desde la versión 8).
    pub const MENU_DE_LA_FILA: u8 = 40;
    /// Con el puntero adentro, la rueda corre las filas de a tres (desde la versión 8).
    pub const CORRER_FILAS_CON_LA_RUEDA: u8 = 41;
    /// Con el foco: las flechas, Inicio, Fin y las de página eligen otra fila; Enter avisa
    /// «abrir» (desde la versión 8).
    pub const ELEGIR_FILA_CON_TECLAS: u8 = 42;
    /// Nunca se corre más de lo que hace falta para ver la última fila (desde la versión 8).
    pub const NO_CORRER_DE_MAS: u8 = 43;
    /// Un clic en un nodo del árbol: en su triángulo abre o cierra la carpeta («alternar»); en
    /// el resto lo elige y lo deja apretado (por si se arrastra); dos seguidos, o uno solo si
    /// el árbol es de un clic, abren la carpeta o el archivo (desde la versión 9).
    pub const TOCAR_NODO: u8 = 44;
    /// Arrastrar un nodo apretado: soltarlo sobre una carpeta que no sea suya avisa «movido»;
    /// fuera del árbol, «afuera» (desde la versión 9).
    pub const ARRASTRAR_NODO: u8 = 45;
    /// Con el foco: las flechas de arriba y abajo, Inicio y Fin eligen otro nodo; la derecha
    /// abre la carpeta o baja a su primer hijo; la izquierda la cierra o sube al padre; Enter
    /// abre (desde la versión 9).
    pub const ELEGIR_NODO_CON_TECLAS: u8 = 46;
    /// A la vista, todo suceso es suyo: lo de abajo no ve nada (un diálogo; desde la versión
    /// 10).
    pub const TOMAR_TODO: u8 = 47;
    /// Cuando el puntero se mueve, marca el botón que está debajo y si está sobre la «×»
    /// (desde la versión 10).
    pub const MARCAR_BOTON: u8 = 48;
    /// Un clic en un botón, o Enter con el marcado, lo elige («tocado») y se esconde; la «×» o
    /// Escape avisan «cerrar» y se esconde; Tab y las flechas de los costados marcan otro botón
    /// (desde la versión 10).
    pub const ELEGIR_BOTON: u8 = 49;
    /// Con el foco, cada tecla escribe, borra o mueve el cursor (Mayús extiende la selección);
    /// si cambió el texto avisa «cambiado», y Enter en un campo de una línea avisa «aceptar»
    /// (desde la versión 11).
    pub const ESCRIBIR: u8 = 50;
    /// Un clic deja el cursor donde cae; arrastrar con el botón apretado selecciona (desde la
    /// versión 11).
    pub const SELECCIONAR_CON_EL_RATON: u8 = 51;
    /// Acomoda la vista para que el cursor se vea y guarda el momento (para el parpadeo; desde
    /// la versión 11).
    pub const AJUSTAR_LA_VISTA: u8 = 52;
    /// En el diálogo que pide un texto, el ratón en su campo: el clic deja el cursor,
    /// arrastrar con el botón apretado selecciona (desde la versión 12).
    pub const SELECCIONAR_EN_EL_DIALOGO: u8 = 53;
    /// En el diálogo que pide un texto: Enter, Escape, Tab y los clics en los botones o en la
    /// «×» son del diálogo; las demás teclas, del campo (desde la versión 12).
    pub const ELEGIR_O_ESCRIBIR: u8 = 54;
    /// En el diálogo que pide un texto, que el cursor de su campo se vea y el momento del
    /// parpadeo (desde la versión 12).
    pub const AJUSTAR_EL_CAMPO_DEL_DIALOGO: u8 = 55;
    /// El divisor: el clic en su raya la toma, moverse la lleva (sin achicar ningún lado de
    /// más) y avisa «cambiado»; soltar la deja (desde la versión 13).
    pub const ARRASTRAR_EL_DIVISOR: u8 = 56;
    /// El globo: aparece cuando el puntero se queda quieto un rato sobre su lugar y se va al
    /// moverse (desde la versión 13).
    pub const MOSTRAR_AL_QUEDARSE_QUIETO: u8 = 57;
    /// La vista: el suceso que es de su contenido (el ratón encima, o apretado desde ella; las
    /// teclas con el foco) lo toma y avisa «entrada», para que la app se lo pase a su módulo
    /// (desde la versión 14).
    pub const PASAR_A_SU_CONTENIDO: u8 = 58;
    /// El diálogo de archivos: abierto, todo suceso es suyo y de su contenido (avisa
    /// «entrada»); lo de abajo no ve nada (desde la versión 14).
    pub const PASAR_TODO_A_SU_CONTENIDO: u8 = 59;
    /// El campo de una línea: con el foco, la tecla escribe con la distribución del teclado de
    /// la entrada (acentos, eñes, teclas muertas: ´ + a = á), borra o mueve el cursor; si
    /// cambió el texto avisa «cambiado», y Enter avisa «aceptar» (desde la versión 15).
    pub const ESCRIBIR_EN_LA_LINEA: u8 = 60;
    /// La lista abierta de la desplegable: con el puntero encima, la rueda corre sus renglones
    /// de a tres, sin pasarse (la última queda abajo de todo); para cuando no entran todos
    /// (desde la versión 20).
    pub const CORRER_LA_LISTA_CON_LA_RUEDA: u8 = 61;
}

pub const FUNCIONES: [Entrada; 61] = [
    entrada(funcion::ENCIMA, "puntero encima"),
    entrada(funcion::CERCA, "puntero cerca"),
    entrada(funcion::TOMAR, "tomar el suceso"),
    entrada(funcion::TOCAR, "tocar"),
    entrada(funcion::ESCONDER_AL_TOCAR, "esconder al tocar"),
    entrada(funcion::ESCONDER_CLIC_AFUERA, "esconder con clic afuera"),
    entrada(funcion::ESCONDER_CON_ESC, "esconder con esc"),
    entrada(funcion::APARECER_CERCA, "aparecer cerca"),
    entrada(funcion::ESCONDER_LEJOS, "esconder lejos"),
    entrada(funcion::MARCAR_RENGLON, "marcar el renglón"),
    entrada(funcion::RESALTAR_MARCADO, "resaltar lo marcado"),
    entrada(funcion::TOMAR_ENCIMA_O_FOCO, "tomar encima o con el foco"),
    entrada(funcion::PRESIONAR, "presionar"),
    entrada(funcion::TOCAR_AL_SOLTAR, "tocar al soltar"),
    entrada(funcion::TOCAR_CON_ENTER, "tocar con enter"),
    entrada(funcion::TOMAR_ENCIMA, "tomar encima"),
    entrada(funcion::ALTERNAR, "alternar"),
    entrada(funcion::DESLIZAR, "deslizar"),
    entrada(funcion::TOMAR_CON_LISTA, "tomar con la lista"),
    entrada(funcion::ELEGIR_EN_LISTA, "elegir en la lista"),
    entrada(funcion::ABRIR_Y_CERRAR, "abrir y cerrar"),
    entrada(funcion::ELEGIR_CON_FLECHAS, "elegir con las flechas"),
    entrada(funcion::ELEGIDO_ES_VALOR, "lo elegido es el valor"),
    entrada(funcion::MARCAR_EN_LISTA, "marcar en la lista"),
    entrada(funcion::DESPLAZAR, "desplazar"),
    entrada(funcion::TOCAR_EN_ZONA, "tocar en la zona"),
    entrada(funcion::APARECER_EN_EL_PUNTERO, "aparecer en el puntero"),
    entrada(funcion::MARCAR_CON_FLECHAS, "marcar con las flechas"),
    entrada(funcion::TOCAR_MARCADO_CON_ENTER, "tocar lo marcado con enter"),
    entrada(funcion::MARCAR_PESTANA, "marcar la pestaña"),
    entrada(funcion::TOCAR_PESTANA, "tocar la pestaña"),
    entrada(funcion::CERRAR_CON_EL_MEDIO, "cerrar con el botón del medio"),
    entrada(funcion::MENU_DE_LA_PESTANA, "menú de la pestaña"),
    entrada(funcion::ARRASTRAR_PESTANA, "arrastrar la pestaña"),
    entrada(funcion::CORRER_PESTANAS_CON_LA_RUEDA, "correr las pestañas con la rueda"),
    entrada(funcion::TRAER_LA_ELEGIDA, "traer la elegida"),
    entrada(funcion::MARCAR_FILA, "marcar la fila"),
    entrada(funcion::ENFOCAR_CON_CLIC, "enfocar con el clic"),
    entrada(funcion::ELEGIR_FILA, "elegir la fila"),
    entrada(funcion::MENU_DE_LA_FILA, "menú de la fila"),
    entrada(funcion::CORRER_FILAS_CON_LA_RUEDA, "correr las filas con la rueda"),
    entrada(funcion::ELEGIR_FILA_CON_TECLAS, "elegir la fila con las teclas"),
    entrada(funcion::NO_CORRER_DE_MAS, "no correr de más"),
    entrada(funcion::TOCAR_NODO, "tocar el nodo"),
    entrada(funcion::ARRASTRAR_NODO, "arrastrar el nodo"),
    entrada(funcion::ELEGIR_NODO_CON_TECLAS, "elegir el nodo con las teclas"),
    entrada(funcion::TOMAR_TODO, "tomar todo"),
    entrada(funcion::MARCAR_BOTON, "marcar el botón"),
    entrada(funcion::ELEGIR_BOTON, "elegir el botón"),
    entrada(funcion::ESCRIBIR, "escribir"),
    entrada(funcion::SELECCIONAR_CON_EL_RATON, "seleccionar con el ratón"),
    entrada(funcion::AJUSTAR_LA_VISTA, "ajustar la vista"),
    entrada(funcion::SELECCIONAR_EN_EL_DIALOGO, "seleccionar en el diálogo"),
    entrada(funcion::ELEGIR_O_ESCRIBIR, "elegir el botón o escribir"),
    entrada(funcion::AJUSTAR_EL_CAMPO_DEL_DIALOGO, "ajustar el campo del diálogo"),
    entrada(funcion::ARRASTRAR_EL_DIVISOR, "arrastrar el divisor"),
    entrada(funcion::MOSTRAR_AL_QUEDARSE_QUIETO, "mostrar al quedarse quieto"),
    entrada(funcion::PASAR_A_SU_CONTENIDO, "pasar a su contenido"),
    entrada(funcion::PASAR_TODO_A_SU_CONTENIDO, "pasar todo a su contenido"),
    entrada(funcion::ESCRIBIR_EN_LA_LINEA, "escribir en la línea"),
    entrada(funcion::CORRER_LA_LISTA_CON_LA_RUEDA, "correr la lista con la rueda"),
];

/// Los bits del aviso de un widget: el número es el bit (se suman con OR sin perder nada).
pub mod aviso {
    /// Tocaron el widget (o uno de sus renglones).
    pub const TOCADO: u8 = 0;
    /// Cambió su valor (la casilla, el deslizador…; desde la versión 3).
    pub const CAMBIADO: u8 = 1;
    /// Pidieron cerrar uno de sus renglones (la «×» de una pestaña; desde la versión 7). Cuál,
    /// en la casilla `PEDIDO` de su capa Contenido.
    pub const CERRAR: u8 = 2;
    /// Movieron un renglón de lugar (arrastraron una pestaña; desde la versión 7). De dónde,
    /// en `DE`; adónde, en `PEDIDO`.
    pub const MOVIDO: u8 = 3;
    /// Pidieron el menú de uno de sus renglones (clic derecho; desde la versión 7). Cuál, en
    /// `PEDIDO`.
    pub const MENU: u8 = 4;
    /// Pidieron abrir el renglón elegido (doble clic o Enter en una lista; desde la versión 8).
    pub const ABRIR: u8 = 5;
    /// Pidieron abrir o cerrar una carpeta del árbol (desde la versión 9). Cuál, en `PEDIDO`;
    /// la app la abre o la cierra y vuelve a dar las filas.
    pub const ALTERNAR: u8 = 6;
    /// Soltaron un renglón arrastrado fuera del widget (un nodo del árbol; desde la versión 9).
    /// Cuál, en `DE`; dónde, en `PUNTERO_X` y `PUNTERO_Y`.
    pub const AFUERA: u8 = 7;
    /// Pidieron aceptar lo escrito (Enter en un campo de un renglón; desde la versión 11).
    pub const ACEPTAR: u8 = 8;
    /// El suceso es del contenido de una vista: la app se lo pasa a su módulo (el editor, la
    /// terminal; desde la versión 14).
    pub const ENTRADA: u8 = 9;
    /// Cuántos hay.
    pub const N: u8 = 10;
}

pub const AVISOS: [Entrada; 10] = [
    entrada(aviso::TOCADO, "tocado"),
    entrada(aviso::CAMBIADO, "cambiado"),
    entrada(aviso::CERRAR, "cerrar"),
    entrada(aviso::MOVIDO, "movido"),
    entrada(aviso::MENU, "menu"),
    entrada(aviso::ABRIR, "abrir"),
    entrada(aviso::ALTERNAR, "alternar"),
    entrada(aviso::AFUERA, "afuera"),
    entrada(aviso::ACEPTAR, "aceptar"),
    entrada(aviso::ENTRADA, "entrada"),
];

/// Los widgets: cada palabra del dialecto. Lo que cada uno enciende y qué nodo usa está en
/// `rustgraph-logica` (`widgets`).
pub mod widget {
    /// Un panel de opciones que aparece al acercar el ratón al borde de un panel.
    pub const CAJA: u8 = 1;
    /// Un rectángulo con un texto que hace algo al tocarlo (desde la versión 2).
    pub const BOTON: u8 = 2;
    /// Un texto quieto (desde la versión 3).
    pub const ETIQUETA: u8 = 3;
    /// Un cuadrito que se marca y se desmarca, con su texto al lado (desde la versión 3).
    pub const CASILLA: u8 = 4;
    /// Un riel con un pomo que elige un número entre un mínimo y un máximo (desde la versión 3).
    pub const DESLIZADOR: u8 = 5;
    /// Muestra la opción elegida; al tocarlo se abre la lista para elegir otra (desde la
    /// versión 3). Sin opciones en la tabla, las da la app: cuántas con `poner_cuantos` y sus
    /// textos al dibujar; si no entran todas, su lista se corre (desde la versión 20).
    pub const DESPLEGABLE: u8 = 6;
    /// Un ícono y un título; al tocarlo se abre la lista de lo que se puede hacer (desde la
    /// versión 3).
    pub const MENU: u8 = 7;
    /// Un fondo que agrupa: lo que va adentro se apila de arriba abajo (desde la versión 3).
    pub const PANEL: u8 = 8;
    /// Un panel con cabecera, título y botón de cerrar (desde la versión 3).
    pub const VENTANA: u8 = 9;
    /// Un fondo repartido en filas y columnas iguales: cada widget va en su celda (desde la
    /// versión 3).
    pub const GRILLA: u8 = 10;
    /// Un fondo con una barra que muestra cuánto se corrió lo de adentro (desde la versión 3).
    pub const DESPLAZABLE: u8 = 11;
    /// La lista de órdenes que aparece con el clic derecho donde está el puntero (desde la
    /// versión 4).
    pub const CONTEXTUAL: u8 = 12;
    /// La franja de arriba que lleva los títulos de los menús, uno al lado del otro (desde la
    /// versión 5).
    pub const BARRA: u8 = 13;
    /// Un título de la barra de menú; al tocarlo se abre la lista de sus órdenes (desde la
    /// versión 5).
    pub const TITULO: u8 = 14;
    /// La franja de los botones con ícono, uno al lado del otro (desde la versión 6).
    pub const HERRAMIENTAS: u8 = 15;
    /// Un botón con ícono y su ayuda al pasar el puntero; puede quedar alternado (desde la
    /// versión 6).
    pub const HERRAMIENTA: u8 = 16;
    /// Una raya que separa dos grupos de herramientas (desde la versión 6).
    pub const SEPARADOR: u8 = 17;
    /// Las pestañas de lo abierto (los archivos de un editor): elegir, cerrar, mover y correr;
    /// los títulos los da la app (desde la versión 7).
    pub const PESTANAS: u8 = 18;
    /// Filas de texto para elegir una y abrirla; las filas las da la app (desde la versión 8).
    pub const LISTA: u8 = 19;
    /// Nodos en carpetas que se abren y se cierran (un explorador de archivos, las operaciones
    /// de una pieza): elegir, abrir, arrastrar; las filas que se ven las da la app (desde la
    /// versión 9).
    pub const ARBOL: u8 = 20;
    /// Una caja en el medio que pide atención (un mensaje, una pregunta): su texto lo da la
    /// app al abrirla y sus botones son sus opciones (desde la versión 10).
    pub const DIALOGO: u8 = 21;
    /// Un renglón donde se escribe (un nombre, una medida, una clave), o varios: su texto vive
    /// en el tensor (desde la versión 11).
    pub const CAMPO: u8 = 22;
    /// El diálogo que pide un texto: el diálogo con un campo entre el texto y los botones (un
    /// nombre nuevo, una medida); lo escrito vive en el tensor (desde la versión 12).
    pub const PEDIR: u8 = 23;
    /// Una barra que se llena mientras algo trabaja: su valor dentro de su rango (desde la
    /// versión 13).
    pub const PROGRESO: u8 = 24;
    /// La raya entre dos zonas que se arrastra para darle más lugar a una o a otra: su valor es
    /// el tamaño de la primera (desde la versión 13).
    pub const DIVISOR: u8 = 25;
    /// El cartelito de ayuda que aparece al dejar el puntero quieto sobre su lugar: su texto es
    /// su etiqueta (desde la versión 13).
    pub const GLOBO: u8 = 26;
    /// Un lugar cuyo contenido es de un módulo con su propia memoria (el editor, la terminal):
    /// el tensor lleva dónde está, el foco y a quién va cada suceso; el módulo, lo de adentro
    /// (desde la versión 14).
    pub const VISTA: u8 = 27;
    /// El diálogo de archivos (abrir, guardar como, elegir una carpeta): una vista que mientras
    /// está abierta tapa todo; su contenido es el módulo que lee las carpetas (desde la
    /// versión 14).
    pub const ARCHIVOS: u8 = 28;
    /// Un renglón donde se escribe con acentos y eñes (un nombre de archivo, una búsqueda,
    /// una clave): hasta 255 bytes de UTF-8 en el tensor (desde la versión 15).
    pub const LINEA: u8 = 29;
    /// Una columna adentro de una franja: lo de adentro va uno debajo del otro (los botones
    /// chicos de la cinta, de a tres); mide lo que su más ancho (desde la versión 17).
    pub const COLUMNA: u8 = 30;
    /// El medidor de arco: un número dentro de su rango, como un tramo encendido de un arco de
    /// tres cuartos de vuelta (la carga, la velocidad); en el medio, el número o el texto de la
    /// app (`titulo_de`), y abajo su etiqueta. Solo muestra (desde la versión 24).
    pub const MEDIDOR: u8 = 31;
    /// La barra de nivel: un número dentro de su rango, como una columna que se llena de abajo
    /// hacia arriba (un tanque, la temperatura). Solo muestra (desde la versión 24).
    pub const NIVEL: u8 = 32;
    /// El indicador: una luz redonda con su etiqueta (o un texto de la app) al lado; su valor
    /// dice cómo está: 0 apagada, 1 encendida (el acento), 2 en falla (el color de lo
    /// destructivo). Solo muestra (desde la versión 24).
    pub const INDICADOR: u8 = 33;
    /// El vúmetro: una aguja sobre una escala con rayas; el último tramo de la escala, el de
    /// peligro, va del color de lo destructivo. Solo muestra (desde la versión 24).
    pub const VUMETRO: u8 = 34;
    /// El gráfico que corre: la línea de los últimos valores de un número, el más nuevo a la
    /// derecha, que corre a la izquierda cada vez que llega uno (la vibración, una
    /// temperatura). Su valor es el último; los de antes los guarda quien lo muestra (la puerta
    /// de entrada). Solo muestra (desde la versión 24).
    pub const GRAFICO: u8 = 35;
    /// La dona: un anillo partido en porciones, una por opción (cortando, moviéndose, parada),
    /// con lo que pesa cada una y al lado sus nombres con el por ciento. Lo que vale cada
    /// porción lo pone la app (`Opcion::valor_de`). Solo muestra (desde la versión 24).
    pub const DONA: u8 = 36;
    /// El brazo robot visto de costado: sus eslabones, cada uno girado por un número de la app
    /// (una opción por articulación, como las porciones de la dona), con el ángulo de cada
    /// articulación en un anillo que flota encima (desde la versión 25).
    pub const BRAZO: u8 = 37;
}

pub const WIDGETS: [Entrada; 37] = [
    entrada(widget::CAJA, "caja"),
    entrada(widget::BOTON, "boton"),
    entrada(widget::ETIQUETA, "etiqueta"),
    entrada(widget::CASILLA, "casilla"),
    entrada(widget::DESLIZADOR, "deslizador"),
    entrada(widget::DESPLEGABLE, "desplegable"),
    entrada(widget::MENU, "menu"),
    entrada(widget::PANEL, "panel"),
    entrada(widget::VENTANA, "ventana"),
    entrada(widget::GRILLA, "grilla"),
    entrada(widget::DESPLAZABLE, "desplazable"),
    entrada(widget::CONTEXTUAL, "contextual"),
    entrada(widget::BARRA, "barra"),
    entrada(widget::TITULO, "titulo"),
    entrada(widget::HERRAMIENTAS, "herramientas"),
    entrada(widget::HERRAMIENTA, "herramienta"),
    entrada(widget::SEPARADOR, "separador"),
    entrada(widget::PESTANAS, "pestanas"),
    entrada(widget::LISTA, "lista"),
    entrada(widget::ARBOL, "arbol"),
    entrada(widget::DIALOGO, "dialogo"),
    entrada(widget::CAMPO, "campo"),
    entrada(widget::PEDIR, "pedir"),
    entrada(widget::PROGRESO, "progreso"),
    entrada(widget::DIVISOR, "divisor"),
    entrada(widget::GLOBO, "globo"),
    entrada(widget::VISTA, "vista"),
    entrada(widget::ARCHIVOS, "archivos"),
    entrada(widget::LINEA, "linea"),
    entrada(widget::COLUMNA, "columna"),
    entrada(widget::MEDIDOR, "medidor"),
    entrada(widget::NIVEL, "nivel"),
    entrada(widget::INDICADOR, "indicador"),
    entrada(widget::VUMETRO, "vumetro"),
    entrada(widget::GRAFICO, "grafico"),
    entrada(widget::DONA, "dona"),
    entrada(widget::BRAZO, "brazo"),
];

/// Los íconos: el número va en la casilla `ICONO` de la capa Contenido de un widget, y el
/// dibujo lo busca en `rustgraph_aspecto::Icono` (en el mismo orden; desde la versión 6). El 0
/// es «ninguno».
pub mod icono {
    pub const CERRAR: u8 = 1;
    pub const MINIMIZAR: u8 = 2;
    pub const MAXIMIZAR: u8 = 3;
    pub const RESTAURAR: u8 = 4;
    pub const MENU: u8 = 5;
    pub const BUSCAR: u8 = 6;
    pub const ATRAS: u8 = 7;
    pub const ADELANTE: u8 = 8;
    pub const ARRIBA: u8 = 9;
    pub const ABAJO: u8 = 10;
    pub const MARCA: u8 = 11;
    pub const MAS: u8 = 12;
    pub const MENOS: u8 = 13;
    pub const AJUSTES: u8 = 14;
    pub const CARPETA: u8 = 15;
    pub const DOCUMENTO: u8 = 16;
    pub const INICIO: u8 = 17;
    pub const INFO: u8 = 18;
    pub const ADVERTENCIA: u8 = 19;
    pub const MALLA: u8 = 20;
    pub const REPRODUCIR: u8 = 21;
    pub const PAUSA: u8 = 22;
    pub const DETENER: u8 = 23;
    pub const PASO: u8 = 24;
    pub const AL_INICIO: u8 = 25;
    pub const GUARDAR: u8 = 26;
    pub const EXPORTAR: u8 = 27;
    pub const TRIANGULO_ABAJO: u8 = 28;
    pub const TRIANGULO_DERECHA: u8 = 29;
    pub const CANGREJO: u8 = 30;
    /// El de encendido: un círculo abierto arriba con una raya al medio (desde la versión 25).
    pub const ENCENDER: u8 = 31;
}

pub const ICONOS: [Entrada; 31] = [
    entrada(icono::CERRAR, "cerrar"),
    entrada(icono::MINIMIZAR, "minimizar"),
    entrada(icono::MAXIMIZAR, "maximizar"),
    entrada(icono::RESTAURAR, "restaurar"),
    entrada(icono::MENU, "menu"),
    entrada(icono::BUSCAR, "buscar"),
    entrada(icono::ATRAS, "atras"),
    entrada(icono::ADELANTE, "adelante"),
    entrada(icono::ARRIBA, "arriba"),
    entrada(icono::ABAJO, "abajo"),
    entrada(icono::MARCA, "marca"),
    entrada(icono::MAS, "mas"),
    entrada(icono::MENOS, "menos"),
    entrada(icono::AJUSTES, "ajustes"),
    entrada(icono::CARPETA, "carpeta"),
    entrada(icono::DOCUMENTO, "documento"),
    entrada(icono::INICIO, "inicio"),
    entrada(icono::INFO, "info"),
    entrada(icono::ADVERTENCIA, "advertencia"),
    entrada(icono::MALLA, "malla"),
    entrada(icono::REPRODUCIR, "reproducir"),
    entrada(icono::PAUSA, "pausa"),
    entrada(icono::DETENER, "detener"),
    entrada(icono::PASO, "paso"),
    entrada(icono::AL_INICIO, "al inicio"),
    entrada(icono::GUARDAR, "guardar"),
    entrada(icono::EXPORTAR, "exportar"),
    entrada(icono::TRIANGULO_ABAJO, "triangulo abajo"),
    entrada(icono::TRIANGULO_DERECHA, "triangulo derecha"),
    entrada(icono::CANGREJO, "cangrejo"),
    entrada(icono::ENCENDER, "encender"),
];

/// Las acciones: lo que hace la ventana cuando se toca un widget que lleva a una de ellas, sin
/// que la app escriba nada (desde la versión 28). El nombre es el destino del widget: un botón
/// con destino «salir» termina el programa. Si la app tiene una función con el mismo nombre,
/// corre la de la app. El 0 es «ninguna».
pub mod accion {
    /// Termina el programa (código 0).
    pub const SALIR: u8 = 1;
    /// Cierra la ventana: en una app de una sola ventana, termina el programa (código 0).
    pub const CERRAR: u8 = 2;
    /// Acepta y termina (código 0): el que la llamó sabe que se aceptó.
    pub const ACEPTAR: u8 = 3;
    /// Cancela y termina con su propio código: el que la llamó sabe que se canceló.
    pub const CANCELAR: u8 = 4;
}

pub const ACCIONES: [Entrada; 4] = [
    entrada(accion::SALIR, "salir"),
    entrada(accion::CERRAR, "cerrar"),
    entrada(accion::ACEPTAR, "aceptar"),
    entrada(accion::CANCELAR, "cancelar"),
];

/// El nombre de una acción (su destino), o `""` si no existe. Para declararla con su número:
/// `nombre_de_accion(accion::SALIR)` es «salir».
pub const fn nombre_de_accion(numero: u8) -> &'static str {
    match nombre(Clave::nueva(cat::ACCIONES, numero)) {
        Some(n) => n,
        None => "",
    }
}

/// Las variantes de un widget: qué aspecto toma con el mismo código (la casilla `VARIANTE` de
/// su capa Contenido). El número es el lugar en esta lista; desde la versión 2.
pub mod variante {
    /// El de siempre.
    pub const NORMAL: u8 = 0;
    /// La acción principal: con el color del acento.
    pub const SUGERIDO: u8 = 1;
    /// La que borra o descarta: con el color de lo destructivo (la etiqueta: un error, desde la
    /// versión 19).
    pub const DESTRUCTIVO: u8 = 2;
    /// Sin fondo hasta que llega el puntero.
    pub const PLANO: u8 = 3;
    /// Acostado: el divisor con la raya a lo ancho (una zona arriba de la otra; desde la
    /// versión 13).
    pub const HORIZONTAL: u8 = 4;
    /// El botón con ícono grande y su texto debajo (los de la cinta; desde la versión 17). En
    /// la etiqueta, la letra grande y de ancho fijo, para números que se leen de lejos (desde la
    /// versión 23).
    pub const GRANDE: u8 = 5;
    /// El botón con ícono chico y su texto al lado (los de la cinta que van de a tres en una
    /// columna; desde la versión 17).
    pub const CHICA: u8 = 6;
    /// El botón con ícono como pestaña (solo su texto; alternado, es la elegida), y la franja de
    /// herramientas como fila de pestañas (desde la versión 17).
    pub const PESTANA: u8 = 7;
    /// El deslizador sin su nombre ni su número: solo el riel, de lado a lado (la barra de la
    /// reproducción; desde la versión 18).
    pub const RIEL: u8 = 8;
    /// La etiqueta en letra chica y tenue: el nombre de un campo, una ayuda (desde la versión 19).
    pub const TENUE: u8 = 9;
    /// La etiqueta en negrita: el título de una ventana (desde la versión 19).
    pub const NEGRITA: u8 = 10;
    /// La etiqueta como cartel: un rectángulo redondeado del acento con su texto en negrita
    /// centrado (lo que espera un comando, un aviso sobre el lienzo; desde la versión 22).
    pub const CARTEL: u8 = 11;
    /// La forma de píldora: las puntas son medio círculo (el radio, la mitad del alto). Va en
    /// la capa Borde del botón, así se suma a la variante del Contenido (`r.pildora()`; desde la
    /// versión 25).
    pub const PILDORA: u8 = 12;
    /// El vúmetro digital: una fila de segmentos que se encienden en verde, siguen en amarillo
    /// y terminan en rojo cuando está a tope (desde la versión 25).
    pub const DIGITAL: u8 = 13;
    /// La casilla como botón redondo de encendido, el de los aparatos: un círculo con el ícono
    /// de encendido que se prende (con su resplandor) al darlo vuelta (desde la versión 25).
    pub const ENCENDIDO: u8 = 14;
    /// El deslizador parado, como los de una consola de sonido: una ranura con su escala y una
    /// tapa con estrías que sube y baja (desde la versión 25).
    pub const FADER: u8 = 15;
    /// El deslizador del jog: el cero en el medio, lo lleno sale del cero hacia el valor, con el
    /// número en una cajita a la izquierda y el mínimo y el máximo a los costados (desde la
    /// versión 25).
    pub const JOG: u8 = 16;
    /// El panel sin dibujo: no pinta fondo, sombra ni borde; solo agrupa y reparte lo que lleva
    /// adentro (el que llena la ventana y arma las filas y columnas; desde la versión 26).
    pub const VACIO: u8 = 17;
    /// El relieve: el botón con volumen (sombra abajo, más claro arriba que abajo y un filo de
    /// luz); hundido al apretarlo. Va en la capa Sombra del botón, así se suma a la variante del
    /// Contenido y al color propio (`.relieve()`); con la capa Sombra apagada
    /// vuelve a ser plano. Desde la versión 28.
    pub const RELIEVE: u8 = 18;
    /// Cuántas hay.
    pub const N: u8 = 19;
}

/// Los nodos de lógica: qué funciones corren y en qué orden (en `rustgraph-logica`, `nodos`).
/// Varios widgets pueden compartir un nodo.
pub mod logica {
    /// El de la caja: aparece en el borde, se recorre, se elige y se esconde.
    pub const CAJA: u8 = 1;
    /// El del botón: se hunde, se suelta y avisa; Enter con el foco (desde la versión 2).
    pub const BOTON: u8 = 2;
    /// El de la etiqueta: solo sabe si el puntero está encima (desde la versión 3).
    pub const ETIQUETA: u8 = 3;
    /// El de la casilla: se da vuelta con un clic o con Espacio (desde la versión 3).
    pub const CASILLA: u8 = 4;
    /// El del deslizador: se hunde, se arrastra y se mueve con las flechas (desde la versión 3).
    pub const DESLIZADOR: u8 = 5;
    /// El de la lista desplegable: se abre, se elige con el clic o las flechas, y lo elegido
    /// es su valor (desde la versión 3).
    pub const DESPLEGABLE: u8 = 6;
    /// El del menú: se abre y cada renglón lleva a su función (desde la versión 3).
    pub const MENU: u8 = 7;
    /// El de los fondos (panel, grilla): toman el ratón que cae sobre ellos, para que no
    /// pase a lo de abajo (desde la versión 3).
    pub const FONDO: u8 = 8;
    /// El de la ventana: un fondo, y el clic en su botón de cerrar avisa (desde la versión 3).
    pub const VENTANA: u8 = 9;
    /// El del desplazable: un fondo que se corre con las flechas (desde la versión 3).
    pub const DESPLAZABLE: u8 = 10;
    /// El del menú contextual: aparece con el clic derecho, se recorre con el puntero o las
    /// flechas, se elige y se esconde (desde la versión 4).
    pub const CONTEXTUAL: u8 = 11;
    /// El del título de la barra de menú: se abre con el clic, se recorre con el puntero o las
    /// flechas y cada orden lleva a su función. Pasar de un título a otro lo hace el director,
    /// que mira a todos (desde la versión 5).
    pub const TITULO: u8 = 12;
    /// El de las pestañas: se eligen, se cierran, se arrastran y se corren; la elegida siempre
    /// se ve (desde la versión 7).
    pub const PESTANAS: u8 = 13;
    /// El de la lista: se elige con el clic o las teclas, se abre con doble clic o Enter, se
    /// corre con la rueda (desde la versión 8).
    pub const LISTA: u8 = 14;
    /// El del árbol: como la lista, más las carpetas que se abren y se cierran (con el clic,
    /// las flechas de los costados o Enter) y los nodos que se arrastran (desde la versión 9).
    pub const ARBOL: u8 = 15;
    /// El del diálogo: mientras está abierto todo es suyo; se elige un botón con el clic,
    /// Enter, Tab o las flechas; Escape o la «×» lo cierran (desde la versión 10).
    pub const DIALOGO: u8 = 16;
    /// El del campo de texto: se enfoca con el clic o Tab, se escribe, se selecciona con el
    /// ratón o con Mayús (desde la versión 11).
    pub const CAMPO: u8 = 17;
    /// El del diálogo que pide un texto: como el del diálogo, y las teclas que no son suyas
    /// van a su campo (desde la versión 12).
    pub const PEDIR: u8 = 18;
    /// El del divisor: se toma su raya y se arrastra (desde la versión 13).
    pub const DIVISOR: u8 = 19;
    /// El del globo: aparece con el puntero quieto (desde la versión 13).
    pub const GLOBO: u8 = 20;
    /// El de la vista: se enfoca con el clic y le pasa a su contenido lo que es suyo (desde la
    /// versión 14).
    pub const VISTA: u8 = 21;
    /// El del diálogo de archivos: abierto, todo es de su contenido (desde la versión 14).
    pub const ARCHIVOS: u8 = 22;
    /// El del campo de una línea: se enfoca con el clic o Tab y se escribe con la
    /// distribución del teclado (desde la versión 15).
    pub const LINEA: u8 = 23;
}

pub const LOGICA: [Entrada; 23] = [
    entrada(logica::CAJA, "caja"),
    entrada(logica::BOTON, "boton"),
    entrada(logica::ETIQUETA, "etiqueta"),
    entrada(logica::CASILLA, "casilla"),
    entrada(logica::DESLIZADOR, "deslizador"),
    entrada(logica::DESPLEGABLE, "desplegable"),
    entrada(logica::MENU, "menu"),
    entrada(logica::FONDO, "fondo"),
    entrada(logica::VENTANA, "ventana"),
    entrada(logica::DESPLAZABLE, "desplazable"),
    entrada(logica::CONTEXTUAL, "contextual"),
    entrada(logica::TITULO, "titulo"),
    entrada(logica::PESTANAS, "pestanas"),
    entrada(logica::LISTA, "lista"),
    entrada(logica::ARBOL, "arbol"),
    entrada(logica::DIALOGO, "dialogo"),
    entrada(logica::CAMPO, "campo"),
    entrada(logica::PEDIR, "pedir"),
    entrada(logica::DIVISOR, "divisor"),
    entrada(logica::GLOBO, "globo"),
    entrada(logica::VISTA, "vista"),
    entrada(logica::ARCHIVOS, "archivos"),
    entrada(logica::LINEA, "linea"),
];

/// Las filas de un catálogo (`None` si el catálogo no existe).
const fn filas(catalogo: u8) -> Option<&'static [Entrada]> {
    match catalogo {
        cat::WIDGETS => Some(&WIDGETS),
        cat::FUNCIONES => Some(&FUNCIONES),
        cat::LOGICA => Some(&LOGICA),
        cat::CAPAS => Some(&CAPAS),
        cat::AVISOS => Some(&AVISOS),
        cat::ICONOS => Some(&ICONOS),
        cat::ACCIONES => Some(&ACCIONES),
        _ => None,
    }
}

/// El nombre de una clave, o `None` si no existe.
pub const fn nombre(c: Clave) -> Option<&'static str> {
    let Some(f) = filas(c.catalogo()) else { return None };
    let mut i = 0;
    while i < f.len() {
        if f[i].numero == c.numero() {
            return Some(f[i].nombre);
        }
        i += 1;
    }
    None
}

/// ¿Existe la clave?
pub const fn existe(c: Clave) -> bool {
    nombre(c).is_some()
}

/// La clave de una palabra dentro de un catálogo (igual letra por letra), o `None`.
pub fn buscar(catalogo: u8, palabra: &str) -> Option<Clave> {
    filas(catalogo)?.iter().find(|e| e.nombre == palabra).map(|e| Clave::nueva(catalogo, e.numero))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    /// Todas las filas de un catálogo como (número, nombre).
    fn todas(catalogo: u8) -> std::vec::Vec<(u8, &'static str)> {
        filas(catalogo).unwrap().iter().map(|e| (e.numero, e.nombre)).collect()
    }

    #[test]
    fn los_catalogos_son_distintos_y_estan_todos() {
        let c = [cat::WIDGETS, cat::FUNCIONES, cat::LOGICA, cat::CAPAS, cat::AVISOS, cat::ICONOS, cat::ACCIONES];
        assert_eq!(c.len(), N_CATALOGOS as usize);
        for (i, a) in c.iter().enumerate() {
            assert_eq!(*a as usize, i, "los catálogos van seguidos desde 0");
        }
        assert_eq!(filas(N_CATALOGOS), None);
    }

    #[test]
    fn la_clave_guarda_catalogo_y_numero() {
        let k = Clave::nueva(cat::CAPAS, capa::BRILLO);
        assert_eq!((k.catalogo(), k.numero()), (cat::CAPAS, capa::BRILLO));
        assert_eq!(Clave::de_bits(k.bits()), k);
        assert_ne!(Clave::nueva(cat::CAPAS, 1), Clave::nueva(cat::AVISOS, 1), "el mismo número en otro catálogo es otra clave");
    }

    #[test]
    fn en_cada_catalogo_numeros_ordenados_y_nombres_unicos() {
        for c in 0..N_CATALOGOS {
            let f = todas(c);
            for w in f.windows(2) {
                assert!(w[0].0 < w[1].0, "catálogo {c}: {} y {}", w[0].1, w[1].1);
            }
            for a in &f {
                assert!(!a.1.is_empty());
                assert_eq!(f.iter().filter(|b| b.1 == a.1).count(), 1, "catálogo {c}: «{}» repetido", a.1);
                let k = Clave::nueva(c, a.0);
                assert_eq!(nombre(k), Some(a.1));
                assert_eq!(buscar(c, a.1), Some(k));
            }
        }
    }

    #[test]
    fn las_capas_entran_en_el_byte_de_activacion_y_en_la_cabecera() {
        for (i, e) in CAPAS.iter().enumerate() {
            assert_eq!(e.numero as usize, i, "{}: el número es el índice", e.nombre);
            assert!(e.numero < 7, "{}: el bit 7 es el de control", e.nombre);
        }
    }

    #[test]
    fn los_avisos_entran_en_la_casilla() {
        // Una casilla lleva 128 bits: a lo sumo 128 avisos.
        assert!(AVISOS.iter().all(|a| a.numero < 128));
    }

    #[test]
    fn lo_que_no_existe_se_dice() {
        assert_eq!(nombre(Clave::nueva(cat::CAPAS, 7)), None);
        assert_eq!(nombre(Clave::nueva(N_CATALOGOS, 0)), None);
        assert!(!existe(Clave::nueva(cat::WIDGETS, 0)), "los widgets empiezan en 1: el 0 es «ninguno»");
        assert!(!existe(Clave::nueva(cat::LOGICA, 0)), "los nodos empiezan en 1: el 0 es «ninguno»");
        assert!(!existe(Clave::nueva(cat::FUNCIONES, 0)), "las funciones empiezan en 1: el 0 es «ninguna»");
        assert!(!existe(Clave::nueva(cat::ACCIONES, 0)), "las acciones empiezan en 1: el 0 es «ninguna»");
        assert_eq!(nombre_de_accion(0), "");
        assert_eq!(nombre_de_accion(accion::SALIR), "salir");
        assert_eq!(buscar(cat::CAPAS, "Sombrero"), None);
        assert_eq!(buscar(cat::CAPAS, "Sombra"), Some(Clave::nueva(cat::CAPAS, capa::SOMBRA)));
    }
}
