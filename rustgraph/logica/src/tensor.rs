//! El tensor del widget: 7 matrices de 8 × 4 casillas (La norma, 7 bis, «El tensor del
//! widget»). Es de RustGraph, para la gráfica: no es el tensor del CAM.
//!
//! Cada casilla lleva un dato de 128 bits (Q64) y un byte de control, lo mismo que viaja en el
//! registro del bus: lo que entra, lo que se guarda y lo que sale miden igual. La dirección de
//! una casilla es la del bus: matriz (3 bits) y casilla (5 bits), en un byte ([`Dir`]).
//!
//! Las matrices son las capas del catálogo (`rustgraph_catalogo::capa`). La matriz 0 es la
//! Transformación y el control del widget ([`c0`]); las demás llevan en su casilla 0 el id de
//! su variante (qué efecto dibujan) y después sus parámetros ([`cn`]). La lógica no vive acá:
//! solo la clave de su nodo.

use motor::q64::Q64;
use rustgraph_catalogo::capa;

/// Matrices del tensor: una por capa.
pub const MATRICES: usize = capa::N;
/// Casillas de cada matriz (8 × 4): las que alcanza el campo casilla del bus (5 bits).
pub const CASILLAS: usize = 32;

/// Las casillas de la matriz 0: la transformación (0 a 7) y el control del widget (8 a 31).
pub mod c0 {
    /// Transformación: centro, z, giro (cuaternión w, x, y, z) y escala.
    pub const CENTRO_X: u8 = 0;
    pub const CENTRO_Y: u8 = 1;
    pub const Z: u8 = 2;
    pub const GIRO: u8 = 3;
    pub const ESCALA: u8 = 7;
    /// El lugar y el tamaño del widget, en píxeles.
    pub const LUGAR_X: u8 = 8;
    pub const LUGAR_Y: u8 = 9;
    pub const ANCHO: u8 = 10;
    pub const ALTO: u8 = 11;
    /// Las capas encendidas: bit n = la capa n; bit 7 = vivo (se ve y se compone).
    pub const ACTIVAS: u8 = 12;
    /// La clave de su nodo de lógica (catálogo Lógica).
    pub const LOGICA: u8 = 13;
    /// El aviso: un bit por aviso del catálogo (dura una vuelta del ciclo T).
    pub const AVISO: u8 = 14;
    /// El estado: bits de [`super::estado`].
    pub const ESTADO: u8 = 15;
    /// El renglón marcado ([`super::NINGUNO`] si ninguno).
    pub const MARCADO: u8 = 16;
    /// El último renglón elegido (lo lee la app junto con el aviso).
    pub const ELEGIDO: u8 = 17;
    /// Cuántos renglones tiene (hasta [`super::MAX_RENGLONES`]).
    pub const RENGLONES: u8 = 18;
    /// El alto de un renglón, en píxeles.
    pub const ALTO_RENGLON: u8 = 19;
    /// El margen entre el borde y los renglones, en píxeles.
    pub const MARGEN: u8 = 20;
    /// Los renglones habilitados: bit n = el renglón n.
    pub const HABILITADOS: u8 = 21;
    /// La zona que lo llama (aparece cuando llega el puntero): x, y, ancho, alto.
    pub const LLAMADA_X: u8 = 22;
    pub const LLAMADA_Y: u8 = 23;
    pub const LLAMADA_ANCHO: u8 = 24;
    pub const LLAMADA_ALTO: u8 = 25;
    /// Los renglones que muestran la opción que va en su lugar: bit n = el renglón n (lo pone
    /// el director según las condiciones de la app; lo lee el dibujo).
    pub const ALTERNAS: u8 = 26;
    /// Los renglones que llevan una raya arriba (separan grupos): bit n = el renglón n. Cada
    /// raya corre hacia abajo [`super::ALTO_RAYA`] píxeles lo que sigue.
    pub const RAYAS: u8 = 27;
    /// Las órdenes del menú contextual que se ven (las que llevan `ver`): bit n = la opción n
    /// de su fila. Los renglones son las que se ven, juntas: el renglón k es la k-ésima de este
    /// número (lo pone el director con las condiciones de la app). Desde la versión 16.
    pub const VISIBLES: u8 = 28;
    /// Lo que ocupa arriba de los renglones el título del menú contextual, en píxeles (0 = sin
    /// título). Desde la versión 16.
    pub const ARRIBA: u8 = 29;
    /// Lo que ocupa a la izquierda de cada texto el dibujo de la orden, en píxeles (0 = sin
    /// dibujos). Desde la versión 16.
    pub const IZQUIERDA: u8 = 30;
    /// El acomodo: cómo se porta el widget adentro de un contenedor que reparte, y cómo reparte
    /// si es un contenedor (bits de [`crate::acomodo`]). Desde la versión 26; antes, libre.
    pub const ACOMODO: u8 = 31;
}

/// Las casillas de las matrices 1 a 6 (las capas de apariencia).
pub mod cn {
    /// El id de la variante: qué efecto dibuja la capa (bits 0 a 7). En la capa Contenido, la
    /// misma casilla lleva el color propio del widget (desde la versión 28): bit 8 = hay color
    /// propio; bits 16 a 39 el color 0xRRGGBB.
    pub const VARIANTE: u8 = 0;
    /// El bit que dice que el widget tiene color propio (el negro también es un color).
    pub const COLOR_HAY: u128 = 1 << 8;
    /// Desde qué bit va el color propio.
    pub const COLOR_DESDE: u32 = 16;
    /// Dónde se dibuja, si no es todo el widget (el resaltado de un renglón): x, y, ancho, alto.
    /// En la capa Contenido, la parte que trabaja: el riel del deslizador, la lista de la
    /// desplegable y del menú.
    pub const ZONA_X: u8 = 1;
    pub const ZONA_Y: u8 = 2;
    pub const ZONA_ANCHO: u8 = 3;
    pub const ZONA_ALTO: u8 = 4;
    /// En la capa Contenido de los widgets con valor (casilla, deslizador): el valor, el
    /// mínimo y el máximo. La casilla va de 0 (sin marcar) a 1 (marcada).
    pub const VALOR: u8 = 5;
    pub const MIN: u8 = 6;
    pub const MAX: u8 = 7;
    /// En la capa Contenido: el ícono que dibuja (`rustgraph_catalogo::icono`; 0 = ninguno).
    pub const ICONO: u8 = 8;
    /// En la capa Contenido de las pestañas (desde la versión 7): la primera que se ve; las que
    /// tienen cambios sin guardar (bit n = la pestaña n); la que está apretada (por si se
    /// arrastra; [`super::NINGUNO`] si ninguna) y dónde se apretó; lo que dice el aviso: el
    /// renglón pedido (cerrar, menú, adónde se movió) y de dónde se movió.
    pub const DESDE: u8 = 9;
    pub const MARCAS: u8 = 10;
    pub const APRETADA: u8 = 11;
    pub const X0: u8 = 12;
    pub const PEDIDO: u8 = 13;
    pub const DE: u8 = 14;
    /// En la capa Contenido del árbol (desde la versión 9): la altura donde se apretó (`X0`
    /// lleva el ancho), para saber si se arrastra.
    pub const Y0: u8 = 15;
    /// El ancho de cada pestaña, un byte por pestaña: casillas 16 a 19 (64 pestañas).
    pub const ANCHOS: u8 = 16;
    /// En la capa Contenido de la lista (desde la versión 8; `DESDE` y `PEDIDO` como en las
    /// pestañas): la fila del último clic y en qué momento (para el doble clic). En las
    /// pestañas: la elegida que se trajo a la vista la última vez.
    pub const ULTIMO: u8 = 20;
    pub const ULTIMO_NS: u8 = 21;
    /// Dónde quedó el puntero la última vez que se movió (las pestañas y la lista: lo marcado
    /// se vuelve a calcular al final de cada vuelta, por si corrieron las filas debajo de él).
    pub const PUNTERO_X: u8 = 22;
    pub const PUNTERO_Y: u8 = 23;
    /// En la capa Contenido del árbol (desde la versión 9): 1 si un clic alcanza para abrir
    /// (`r.un_clic()`), 0 si hace falta el doble clic.
    pub const UN_CLIC: u8 = 24;
    /// En la capa Contenido del diálogo (desde la versión 10): cuántos renglones ocupa su texto
    /// (lo cuenta `abrir_dialogo`). La caja va en `ZONA`.
    pub const LINEAS: u8 = 25;
    /// En la capa Contenido del campo (desde la versión 11): el cursor y el ancla de la
    /// selección (en bytes), cuánto se corrió el texto a lo ancho y a lo alto, el ancho útil
    /// y el modo (bit 0: contraseña; bit 1: varios renglones). El texto va en la capa Reserva
    /// (casillas 1 a 16; su largo, en la 17) y el momento de la última vuelta en `ULTIMO_NS`.
    pub const CURSOR: u8 = 26;
    pub const ANCLA: u8 = 27;
    pub const DESP: u8 = 28;
    pub const DESPV: u8 = 29;
    pub const ANCHO_UTIL: u8 = 30;
    pub const MODO: u8 = 31;
    /// En la capa Contenido de la dona (desde la versión 24): lo que vale cada porción, de la 9
    /// a la 14 (una por opción, en Q64; ver [`super::MAX_PARTES`]).
    pub const PARTES: u8 = 9;
}

/// Las porciones de una dona, a lo sumo (sus casillas: `cn::PARTES` en adelante).
pub const MAX_PARTES: usize = 6;

/// Las casillas de la capa Sombra (matriz 2) cuando la app pide una sombra propia
/// (`r.sombra`; desde la versión 23). Sin sombra propia quedan en cero y se usa la del tema.
pub mod cs {
    /// El color y cuánto se ve: bit 32 = hay sombra propia; bits 24-31 la opacidad; bits 0-23
    /// el color 0xRRGGBB.
    pub const COLOR: u8 = 1;
    /// Cuántos píxeles baja (negativo: sube).
    pub const DY: u8 = 2;
    /// En cuántos píxeles se apaga.
    pub const BLUR: u8 = 3;
    /// Cuántos píxeles se corre a la derecha (negativo: a la izquierda).
    pub const DX: u8 = 4;
    /// El bit que dice que hay sombra propia (el negro también es un color).
    pub const HAY: u128 = 1 << 32;
}

/// Las casillas de la capa Brillo (matriz 5) cuando la app le da luz propia a un panel
/// (`r.luz`; desde la versión 23). Sin luz propia quedan en cero.
pub mod cb {
    /// El color y la fuerza: bit 32 = hay luz propia; bits 24-31 la fuerza; bits 0-23 el color
    /// 0xRRGGBB.
    pub const COLOR: u8 = 1;
    /// Hasta cuántos píxeles llega.
    pub const ALCANCE: u8 = 2;
    /// La esquina por donde entra (0 a 3, ver `Luz::numero_esquina`).
    pub const DESDE: u8 = 3;
    /// El bit que dice que hay luz propia.
    pub const HAY: u128 = 1 << 32;
}

/// Las casillas de la capa Resaltado (matriz 4) cuando la app le da una luz que corre por el
/// borde (`r.luz_que_corre`; desde la versión 24). Sin ella quedan en cero.
pub mod cr {
    /// El color y la fuerza: bit 32 = hay luz que corre; bits 24-31 la fuerza; bits 0-23 el
    /// color 0xRRGGBB.
    pub const COLOR: u8 = 1;
    /// Lo que tarda una vuelta, en milisegundos.
    pub const VUELTA: u8 = 2;
    /// Cuánto de la vuelta ocupa cada cometa, en por ciento.
    pub const LARGO: u8 = 3;
    /// Lo ancho del núcleo, en píxeles.
    pub const GROSOR: u8 = 4;
    /// Dónde va la cabeza ahora: la fracción de la vuelta, de 0 a 1 (la pone el reloj).
    pub const FASE: u8 = 5;
    /// El bit que dice que hay luz que corre.
    pub const HAY: u128 = 1 << 32;
}

/// Un puntero que todavía no se movió (lejos de todo).
pub const SIN_PUNTERO: i64 = -1_000_000;

/// Los bits del estado (casilla [`c0::ESTADO`]).
pub mod estado {
    /// El puntero está sobre el widget.
    pub const ENCIMA: u128 = 1 << 0;
    /// El puntero está en la zona que lo llama.
    pub const CERCA: u128 = 1 << 1;
    /// El suceso de esta vuelta es para el widget: nadie más lo ve.
    pub const TOMADO: u128 = 1 << 2;
    /// Hundido: se apretó encima y todavía no se soltó.
    pub const PRESIONADO: u128 = 1 << 3;
    /// Tiene el foco: las teclas son para él (lo mueve el director con Tab).
    pub const FOCO: u128 = 1 << 4;
    /// Su lista está abierta (la desplegable, el menú).
    pub const ABIERTO: u128 = 1 << 5;
    /// Apagado: no se puede tocar (la condición de su fila no se cumple; lo pone el director en
    /// cada vuelta).
    pub const APAGADO: u128 = 1 << 6;
    /// Alternado: queda marcado mientras se cumple la condición `activo_si` de su fila (lo pone
    /// el director en cada vuelta).
    pub const ACTIVO: u128 = 1 << 7;
    /// Arrastrando un renglón (una pestaña; desde la versión 7).
    pub const ARRASTRANDO: u128 = 1 << 8;
    /// El puntero está sobre la «×» del renglón marcado (una pestaña; desde la versión 7).
    pub const SOBRE_CERRAR: u128 = 1 << 9;
}

/// Lo que ocupa a lo alto la raya que separa dos grupos de renglones, en píxeles.
pub const ALTO_RAYA: i64 = 9;

/// Ningún renglón.
pub const NINGUNO: i64 = -1;
/// Renglones a lo sumo: un bit por renglón en [`c0::HABILITADOS`].
pub const MAX_RENGLONES: i64 = 128;

/// El bit vivo de las capas encendidas (7 señales + 1 de control).
pub const VIVO: u128 = 1 << 7;

/// El byte de control de una casilla: la señal de que cambió (para que el director lo mande
/// por el bus). El bit 7 es el del bus («sigue otro paquete de la tanda»).
pub const CAMBIO: u8 = 1 << 0;

/// La dirección de una casilla, igual que en la cabecera del bus: matriz (3 bits) y casilla
/// (5 bits).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Dir(u8);

impl Dir {
    pub const fn nueva(matriz: u8, casilla: u8) -> Dir {
        Dir(((matriz & 0x7) << 5) | (casilla & 0x1F))
    }

    /// Una casilla de la matriz 0.
    pub const fn c0(casilla: u8) -> Dir {
        Dir::nueva(0, casilla)
    }

    pub const fn matriz(self) -> u8 {
        self.0 >> 5
    }

    pub const fn casilla(self) -> u8 {
        self.0 & 0x1F
    }

    /// ¿Existe en el tensor? (la matriz 7 no: el campo tiene lugar, el tensor no).
    pub const fn valida(self) -> bool {
        (self.matriz() as usize) < MATRICES
    }
}

/// El tensor del widget. Tamaño fijo: 7 × 32 × 16 bytes de datos + 7 × 32 de control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TensorWidget {
    dato: [[Q64; CASILLAS]; MATRICES],
    control: [[u8; CASILLAS]; MATRICES],
}

impl Default for TensorWidget {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl TensorWidget {
    /// Todo en cero, sin renglón marcado, apagado.
    pub const fn nuevo() -> Self {
        let mut t = TensorWidget { dato: [[Q64::CERO; CASILLAS]; MATRICES], control: [[0; CASILLAS]; MATRICES] };
        t.dato[0][c0::MARCADO as usize] = Q64(NINGUNO as i128);
        t.dato[0][c0::ELEGIDO as usize] = Q64(NINGUNO as i128);
        t.dato[0][c0::ESCALA as usize] = Q64::UNO;
        // Sin giro: el cuaternión identidad (w = 1).
        t.dato[0][c0::GIRO as usize] = Q64::UNO;
        t
    }

    /// El dato de una casilla (cero si la dirección no existe).
    pub const fn leer(&self, d: Dir) -> Q64 {
        if !d.valida() {
            return Q64::CERO;
        }
        self.dato[d.matriz() as usize][d.casilla() as usize]
    }

    /// Escribe una casilla; si el dato cambia, levanta [`CAMBIO`] en su byte de control.
    /// Devuelve `false` si la dirección no existe.
    #[must_use = "devuelve false si la dirección no existe"]
    pub fn escribir(&mut self, d: Dir, v: Q64) -> bool {
        if !d.valida() {
            return false;
        }
        let (m, c) = (d.matriz() as usize, d.casilla() as usize);
        if self.dato[m][c] != v {
            self.dato[m][c] = v;
            self.control[m][c] |= CAMBIO;
        }
        true
    }

    /// El byte de control de una casilla.
    pub const fn control(&self, d: Dir) -> u8 {
        if !d.valida() {
            return 0;
        }
        self.control[d.matriz() as usize][d.casilla() as usize]
    }

    /// Borra las señales de cambio (lo hace el director después de mandarlas).
    pub fn limpiar_cambios(&mut self) {
        self.control = [[0; CASILLAS]; MATRICES];
    }

    // ── Atajos de las capas de apariencia ──

    /// Un entero de la capa Contenido (guardado como Q64 entero).
    pub const fn entero_cn(&self, casilla: u8) -> i64 {
        self.leer(Dir::nueva(capa::CONTENIDO, casilla)).piso()
    }

    /// Pone un entero en la capa Contenido.
    pub fn poner_entero_cn(&mut self, casilla: u8, v: i64) {
        assert!(self.escribir(Dir::nueva(capa::CONTENIDO, casilla), Q64::de_entero(v)), "la casilla existe");
    }

    /// Guarda la sombra propia en la capa Sombra (casillas [`cs`]).
    pub fn poner_sombra(&mut self, s: crate::relaciones::Sombra) {
        let color = cs::HAY | (s.opacidad as u128) << 24 | (s.color & 0xFF_FFFF) as u128;
        assert!(self.escribir(Dir::nueva(capa::SOMBRA, cs::COLOR), Q64(color as i128)), "la casilla existe");
        assert!(self.escribir(Dir::nueva(capa::SOMBRA, cs::DY), Q64::de_entero(s.dy as i64)), "la casilla existe");
        assert!(self.escribir(Dir::nueva(capa::SOMBRA, cs::BLUR), Q64::de_entero(s.blur as i64)), "la casilla existe");
        assert!(self.escribir(Dir::nueva(capa::SOMBRA, cs::DX), Q64::de_entero(s.dx as i64)), "la casilla existe");
    }

    /// Guarda la luz propia en la capa Brillo (casillas [`cb`]).
    pub fn poner_luz(&mut self, l: crate::Luz) {
        let color = cb::HAY | (l.fuerza as u128) << 24 | (l.color & 0xFF_FFFF) as u128;
        assert!(self.escribir(Dir::nueva(capa::BRILLO, cb::COLOR), Q64(color as i128)), "la casilla existe");
        assert!(self.escribir(Dir::nueva(capa::BRILLO, cb::ALCANCE), Q64::de_entero(l.alcance as i64)), "la casilla existe");
        assert!(self.escribir(Dir::nueva(capa::BRILLO, cb::DESDE), Q64::de_entero(l.numero_esquina() as i64)), "la casilla existe");
    }

    /// Guarda la luz que corre por el borde (con la fase en cero).
    pub fn poner_luz_que_corre(&mut self, l: crate::LuzQueCorre) {
        let color = cr::HAY | (l.fuerza as u128) << 24 | (l.color & 0xFF_FFFF) as u128;
        let c = capa::RESALTADO;
        assert!(self.escribir(Dir::nueva(c, cr::COLOR), Q64(color as i128)), "la casilla existe");
        assert!(self.escribir(Dir::nueva(c, cr::VUELTA), Q64::de_entero(l.vuelta_ms as i64)), "la casilla existe");
        assert!(self.escribir(Dir::nueva(c, cr::LARGO), Q64::de_entero(l.largo as i64)), "la casilla existe");
        assert!(self.escribir(Dir::nueva(c, cr::GROSOR), Q64::de_entero(l.grosor as i64)), "la casilla existe");
        assert!(self.escribir(Dir::nueva(c, cr::FASE), Q64::CERO), "la casilla existe");
    }

    /// La luz que corre por el borde, si la app le dio una.
    pub const fn luz_que_corre(&self) -> Option<crate::LuzQueCorre> {
        let c = capa::RESALTADO;
        let color = self.leer(Dir::nueva(c, cr::COLOR)).0 as u128;
        if color & cr::HAY == 0 {
            return None;
        }
        Some(crate::LuzQueCorre {
            color: (color & 0xFF_FFFF) as u32,
            fuerza: (color >> 24) as u8,
            vuelta_ms: self.leer(Dir::nueva(c, cr::VUELTA)).piso() as u32,
            largo: self.leer(Dir::nueva(c, cr::LARGO)).piso() as u8,
            grosor: self.leer(Dir::nueva(c, cr::GROSOR)).piso() as u8,
        })
    }

    /// Dónde va la cabeza de la luz que corre: la fracción de la vuelta, de 0 a 1.
    pub const fn fase_luz(&self) -> Q64 {
        self.leer(Dir::nueva(capa::RESALTADO, cr::FASE))
    }

    /// Mueve la luz que corre a la fase `f` (de 0 a 1). `false` si no tiene o no cambió.
    pub fn poner_fase_luz(&mut self, f: Q64) -> bool {
        if self.luz_que_corre().is_none() || self.fase_luz() == f {
            return false;
        }
        self.escribir(Dir::nueva(capa::RESALTADO, cr::FASE), f)
    }

    /// La luz propia, si la app le dio una.
    pub const fn luz(&self) -> Option<crate::Luz> {
        let color = self.leer(Dir::nueva(capa::BRILLO, cb::COLOR)).0 as u128;
        if color & cb::HAY == 0 {
            return None;
        }
        Some(crate::Luz {
            color: (color & 0xFF_FFFF) as u32,
            fuerza: (color >> 24) as u8,
            alcance: self.leer(Dir::nueva(capa::BRILLO, cb::ALCANCE)).piso() as u32,
            desde: crate::Luz::esquina_de(self.leer(Dir::nueva(capa::BRILLO, cb::DESDE)).piso() as u8),
        })
    }

    /// La sombra propia, si la app pidió una; `None`: la del tema.
    pub const fn sombra(&self) -> Option<crate::relaciones::Sombra> {
        let color = self.leer(Dir::nueva(capa::SOMBRA, cs::COLOR)).0 as u128;
        if color & cs::HAY == 0 {
            return None;
        }
        Some(crate::relaciones::Sombra {
            color: (color & 0xFF_FFFF) as u32,
            opacidad: (color >> 24) as u8,
            dx: self.leer(Dir::nueva(capa::SOMBRA, cs::DX)).piso() as i8,
            dy: self.leer(Dir::nueva(capa::SOMBRA, cs::DY)).piso() as i8,
            blur: self.leer(Dir::nueva(capa::SOMBRA, cs::BLUR)).piso() as u8,
        })
    }

    // ── Atajos de la matriz 0 (enteros y bits guardados crudos, sin escala) ──

    /// Una casilla de la matriz 0 como entero crudo (cuentas, renglones).
    pub const fn entero(&self, casilla: u8) -> i64 {
        self.leer(Dir::c0(casilla)).0 as i64
    }

    /// Pone un entero crudo en una casilla de la matriz 0. Una casilla que no existe es una falla
    /// del programa (las casillas son constantes de [`c0`]): se detiene diciéndolo.
    pub fn poner_entero(&mut self, casilla: u8, v: i64) {
        assert!(self.escribir(Dir::c0(casilla), Q64(v as i128)), "la casilla {casilla} de la matriz 0 no existe");
    }

    /// La variante de la capa `capa` (su casilla [`cn::VARIANTE`]): qué efecto dibuja.
    pub const fn variante(&self, capa: u8) -> u8 {
        self.leer(Dir::nueva(capa, cn::VARIANTE)).0 as u8
    }

    /// Pone la variante de la capa `capa` (sin tocar el color propio, que va en la misma
    /// casilla). `false` si la capa no existe (la 0 no tiene variante).
    #[must_use = "devuelve false si la capa no existe"]
    pub fn poner_variante(&mut self, capa: u8, v: u8) -> bool {
        if capa == 0 || capa as usize >= MATRICES {
            return false;
        }
        let d = Dir::nueva(capa, cn::VARIANTE);
        let resto = self.leer(d).0 as u128 & !0xFF;
        self.escribir(d, Q64((resto | v as u128) as i128))
    }

    /// Guarda el color propio del widget (0xRRGGBB) en la casilla de la variante de su capa
    /// Contenido (ver [`cn::COLOR_HAY`]).
    pub fn poner_color(&mut self, color: u32) {
        let d = Dir::nueva(capa::CONTENIDO, cn::VARIANTE);
        let v = self.leer(d).0 as u128 & 0xFF;
        let casilla = v | cn::COLOR_HAY | ((color & 0xFF_FFFF) as u128) << cn::COLOR_DESDE;
        assert!(self.escribir(d, Q64(casilla as i128)), "la casilla existe");
    }

    /// El color propio del widget (0xRRGGBB), si la app le puso uno; `None`: el del tema.
    pub const fn color(&self) -> Option<u32> {
        let c = self.leer(Dir::nueva(capa::CONTENIDO, cn::VARIANTE)).0 as u128;
        if c & cn::COLOR_HAY == 0 {
            return None;
        }
        Some((c >> cn::COLOR_DESDE) as u32 & 0xFF_FFFF)
    }

    /// El valor del widget (casilla [`cn::VALOR`] de su capa Contenido).
    pub const fn valor(&self) -> Q64 {
        self.leer(Dir::nueva(capa::CONTENIDO, cn::VALOR))
    }

    /// El mínimo y el máximo de su valor.
    /// Lo que vale la porción `k` de la dona (cero si no existe).
    pub const fn parte(&self, k: usize) -> Q64 {
        if k >= MAX_PARTES {
            return Q64::CERO;
        }
        self.leer(Dir::nueva(capa::CONTENIDO, cn::PARTES + k as u8))
    }

    /// Pone lo que vale la parte `k`: la porción de la dona (el director no la deja negativa)
    /// o el ángulo de la articulación del brazo (con signo). `false` si no existe.
    pub fn poner_parte(&mut self, k: usize, v: Q64) -> bool {
        if k >= MAX_PARTES {
            return false;
        }
        self.escribir(Dir::nueva(capa::CONTENIDO, cn::PARTES + k as u8), v)
    }

    pub const fn rango(&self) -> (Q64, Q64) {
        (self.leer(Dir::nueva(capa::CONTENIDO, cn::MIN)), self.leer(Dir::nueva(capa::CONTENIDO, cn::MAX)))
    }

    /// Pone el valor. `false` (y no lo toca) si queda fuera de su rango.
    #[must_use = "devuelve false si el valor queda fuera de su rango"]
    pub fn poner_valor(&mut self, v: Q64) -> bool {
        let (min, max) = self.rango();
        v >= min && v <= max && self.escribir(Dir::nueva(capa::CONTENIDO, cn::VALOR), v)
    }

    /// Pone el rango y el valor juntos. `false` (y no toca nada) si el mínimo pasa al máximo o
    /// el valor queda afuera.
    #[must_use = "devuelve false si el rango está al revés o el valor queda afuera"]
    pub fn poner_rango(&mut self, min: Q64, max: Q64, v: Q64) -> bool {
        if min > max || v < min || v > max {
            return false;
        }
        let c = capa::CONTENIDO;
        self.escribir(Dir::nueva(c, cn::MIN), min) && self.escribir(Dir::nueva(c, cn::MAX), max) && self.escribir(Dir::nueva(c, cn::VALOR), v)
    }

    /// Una casilla de la matriz 0 como 128 bits.
    pub const fn bits(&self, casilla: u8) -> u128 {
        self.leer(Dir::c0(casilla)).0 as u128
    }

    /// Como [`Self::poner_entero`], con 128 bits.
    pub fn poner_bits(&mut self, casilla: u8, v: u128) {
        assert!(self.escribir(Dir::c0(casilla), Q64(v as i128)), "la casilla {casilla} de la matriz 0 no existe");
    }

    /// Prende o apaga bits de una casilla de la matriz 0.
    pub fn con_bits(&mut self, casilla: u8, bits: u128, si: bool) {
        let v = self.bits(casilla);
        self.poner_bits(casilla, if si { v | bits } else { v & !bits });
    }

    /// ¿Está vivo (se ve y se compone)?
    pub const fn visible(&self) -> bool {
        self.bits(c0::ACTIVAS) & VIVO != 0
    }

    /// ¿La capa `n` está encendida?
    pub const fn encendida(&self, n: u8) -> bool {
        n < 7 && self.bits(c0::ACTIVAS) & (1 << n) != 0
    }

    /// ¿El renglón `n` está habilitado?
    pub const fn habilitado(&self, n: i64) -> bool {
        n >= 0 && n < MAX_RENGLONES && n < self.entero(c0::RENGLONES) && self.bits(c0::HABILITADOS) & (1 << n) != 0
    }

    /// Un rectángulo guardado en cuatro casillas seguidas desde `d`: (x, y, ancho, alto).
    pub const fn rect(&self, d: Dir) -> [Q64; 4] {
        let (m, c) = (d.matriz(), d.casilla());
        [self.leer(Dir::nueva(m, c)), self.leer(Dir::nueva(m, c + 1)), self.leer(Dir::nueva(m, c + 2)), self.leer(Dir::nueva(m, c + 3))]
    }

    /// Guarda un rectángulo en cuatro casillas seguidas desde `d`. Si no caben en la matriz es una
    /// falla del programa: se detiene diciéndolo.
    pub fn poner_rect(&mut self, d: Dir, r: [Q64; 4]) {
        let (m, c) = (d.matriz(), d.casilla());
        assert!(d.valida() && (c as usize) + 4 <= CASILLAS, "el rectángulo desde la casilla {c} de la matriz {m} no cabe");
        for (i, v) in r.into_iter().enumerate() {
            let _dentro = self.escribir(Dir::nueva(m, c + i as u8), v); // comprobado arriba
        }
    }
}

// Tamaño anotado arriba, comprobado al compilar.
const _: () = assert!(core::mem::size_of::<TensorWidget>() == MATRICES * CASILLAS * 16 + MATRICES * CASILLAS);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_sombra_propia_va_y_vuelve() {
        let mut t = TensorWidget::nuevo();
        assert_eq!(t.sombra(), None, "sin pedirla, la del tema");
        // El negro también es un color: el bit HAY lo distingue de «sin sombra».
        let negra = crate::relaciones::Sombra { color: 0, opacidad: 255, dx: 32, dy: -32, blur: 48 };
        t.poner_sombra(negra);
        assert_eq!(t.sombra(), Some(negra));
        let magenta = crate::relaciones::Sombra { color: 0xE040FF, opacidad: 200, dx: -5, dy: 7, blur: 18 };
        t.poner_sombra(magenta);
        assert_eq!(t.sombra(), Some(magenta));
    }

    #[test]
    fn la_luz_propia_va_y_vuelve() {
        use crate::{Esquina, Luz};
        let mut t = TensorWidget::nuevo();
        assert_eq!(t.luz(), None);
        for desde in [Esquina::ArribaIzquierda, Esquina::ArribaDerecha, Esquina::AbajoIzquierda, Esquina::AbajoDerecha] {
            let l = Luz { color: 0x123456, fuerza: 18, alcance: 400, desde };
            t.poner_luz(l);
            assert_eq!(t.luz(), Some(l));
        }
    }

    #[test]
    fn la_direccion_es_la_del_bus() {
        let d = Dir::nueva(4, 31);
        assert_eq!((d.matriz(), d.casilla()), (4, 31));
        assert!(d.valida());
        assert!(!Dir::nueva(7, 0).valida(), "la matriz 7 no existe en el tensor");
        assert_eq!(CASILLAS, 32, "5 bits de casilla en la cabecera del bus");
    }

    #[test]
    fn escribir_marca_el_cambio_solo_si_cambia() {
        let mut t = TensorWidget::nuevo();
        let d = Dir::c0(c0::LUGAR_X);
        assert!(t.escribir(d, Q64::CERO));
        assert_eq!(t.control(d), 0, "el mismo dato no es un cambio");
        assert!(t.escribir(d, Q64::UNO));
        assert_eq!(t.control(d) & CAMBIO, CAMBIO);
        t.limpiar_cambios();
        assert_eq!(t.control(d), 0);
        assert!(!t.escribir(Dir::nueva(7, 0), Q64::UNO), "lo que no existe se dice");
    }

    #[test]
    fn el_control_de_la_matriz_0_no_pisa_la_transformacion() {
        assert!(c0::ESCALA < c0::LUGAR_X);
        assert!(c0::IZQUIERDA < c0::ACOMODO && (c0::ACOMODO as usize) < CASILLAS, "el acomodo es la última casilla");
        assert!(cn::ZONA_ALTO < cn::VALOR && cn::MAX < CASILLAS as u8);
    }

    #[test]
    fn el_valor_no_sale_de_su_rango() {
        let q = Q64::de_entero;
        let mut t = TensorWidget::nuevo();
        assert!(!t.poner_rango(q(5), q(1), q(3)), "al revés");
        assert!(!t.poner_rango(q(0), q(10), q(11)), "el valor afuera");
        assert!(t.poner_rango(q(0), q(10), q(4)));
        assert_eq!((t.valor(), t.rango()), (q(4), (q(0), q(10))));
        assert!(!t.poner_valor(q(-1)) && !t.poner_valor(q(11)));
        assert_eq!(t.valor(), q(4), "lo que no entra no se toca");
        assert!(t.poner_valor(q(10)));
    }

    #[test]
    fn renglones_habilitados() {
        let mut t = TensorWidget::nuevo();
        t.poner_entero(c0::RENGLONES, 3);
        t.poner_bits(c0::HABILITADOS, 0b101);
        assert!(t.habilitado(0) && !t.habilitado(1) && t.habilitado(2));
        assert!(!t.habilitado(3) && !t.habilitado(NINGUNO));
    }
}
