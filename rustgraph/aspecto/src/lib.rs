//! rustgraph-aspecto: identidad visual de RustGraph.
//!
//! - [`Paleta`]: colores planos claro/oscuro (fondo, vista, cabecera, acento…), y los colores
//!   del código que salen de ella ([`EsquemaCodigo`]).
//! - [`Icono`]: íconos simbólicos monocromo, vectoriales, dibujados con bordes
//!   suavizados a cualquier tamaño y teñidos con un solo color.
//!
//! Estilo plano y sobrio: superficies lisas, esquinas redondeadas, el acento
//! naranja de LINCAT (el verde manzana en el tema verde) y trazos de grosor uniforme. Todo el dibujo es propio; no usa recursos
//! de ningún otro toolkit. Sin alloc, sin floats.

#![no_std]

use rustgraph_render::{cobertura16, isqrt64, Rgb, Surface};

// ══════════════════════════════════════════════════════════════════════════════
// 1. PALETA
// ══════════════════════════════════════════════════════════════════════════════

/// Colores con nombre, como 0xRRGGBB, para el color propio de un widget
/// (`.color(VERDE)`). Cualquier otro se escribe con su número: `.color(0x2E7D32)`.
pub mod color {
    pub const ROJO: u32 = 0xD3_2F_2F;
    pub const VERDE: u32 = 0x2E_7D_32;
    pub const AZUL: u32 = 0x15_65_C0;
    pub const CELESTE: u32 = 0x02_88_D1;
    pub const AMARILLO: u32 = 0xF9_A8_25;
    /// El naranja de LINCAT del tema claro (el oscuro usa 0xF5821E).
    pub const NARANJA: u32 = 0xE0_6C_00;
    pub const VIOLETA: u32 = 0x6A_1B_9A;
    pub const GRIS: u32 = 0x75_75_75;
    pub const BLANCO: u32 = 0xFF_FF_FF;
    pub const NEGRO: u32 = 0x00_00_00;
}

/// El color 0xRRGGBB como [`Rgb`].
pub const fn rgb_de(c: u32) -> Rgb {
    Rgb::new((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// La letra que se lee sobre el fondo `c`: casi negra sobre un fondo claro, blanca sobre uno
/// oscuro.
pub const fn letra_sobre(c: Rgb) -> Rgb {
    if (c.r as u32 * 299 + c.g as u32 * 587 + c.b as u32 * 114) / 1000 > 150 {
        Rgb::new(20, 20, 20)
    } else {
        Rgb::new(255, 255, 255)
    }
}

/// Mezcla `a` sobre `b` con opacidad `t` (0–255). `const` para armar temas.
pub const fn mezclar(a: Rgb, b: Rgb, t: u8) -> Rgb {
    let t = t as u32;
    let it = 255 - t;
    Rgb::new(
        ((a.r as u32 * t + b.r as u32 * it) / 255) as u8,
        ((a.g as u32 * t + b.g as u32 * it) / 255) as u8,
        ((a.b as u32 * t + b.b as u32 * it) / 255) as u8,
    )
}

/// El verde manzana del tema verde: fuerte, no pastel; sobre él se lee el negro.
pub const VERDE_MANZANA: Rgb = Rgb::new(118, 196, 24);

/// Los temas: la paleta que elige una app. Son tres: oscuro (con el naranja de LINCAT), verde
/// (el oscuro con el acento verde manzana, para otra app) y claro. Las apps de LINCAT de hoy usan
/// el oscuro y el claro; el verde está para la que lo quiera.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Tema {
    Oscuro,
    Verde,
    Claro,
}

impl Tema {
    /// Los tres, en el orden en que se pasa de uno a otro.
    pub const TODOS: [Tema; 3] = [Tema::Oscuro, Tema::Verde, Tema::Claro];

    pub const fn paleta(self) -> Paleta {
        match self {
            Tema::Oscuro => Paleta::oscura(),
            Tema::Verde => Paleta::verde(),
            Tema::Claro => Paleta::clara(),
        }
    }

    /// El que sigue: oscuro → verde → claro → oscuro.
    pub const fn siguiente(self) -> Self {
        match self {
            Tema::Oscuro => Tema::Verde,
            Tema::Verde => Tema::Claro,
            Tema::Claro => Tema::Oscuro,
        }
    }

    /// Su nombre en la configuración y en la pantalla.
    pub const fn nombre(self) -> &'static str {
        match self {
            Tema::Oscuro => "oscuro",
            Tema::Verde => "verde",
            Tema::Claro => "claro",
        }
    }

    /// El tema de ese nombre (el de la configuración).
    pub fn de_nombre(n: &str) -> Option<Self> {
        Self::TODOS.into_iter().find(|t| t.nombre() == n)
    }
}

/// Colores base de la interfaz. Los tonos de controles se derivan mezclando
/// el texto sobre el fondo (como una capa translúcida), así se adaptan solos
/// a claro y oscuro.
#[derive(Copy, Clone, Debug)]
pub struct Paleta {
    /// Fondo de ventana.
    pub fondo: Rgb,
    /// Superficie de contenido (listas, tarjetas, campos).
    pub vista: Rgb,
    /// Barra de cabecera de la ventana activa.
    pub cabecera: Rgb,
    /// Barra de cabecera de una ventana inactiva.
    pub cabecera_inactiva: Rgb,
    /// Texto e íconos.
    pub texto: Rgb,
    /// Texto secundario / íconos deshabilitados.
    pub texto_tenue: Rgb,
    /// Color de acento (selección, foco, acción sugerida): el naranja de LINCAT.
    pub acento: Rgb,
    /// Texto sobre el acento.
    pub sobre_acento: Rgb,
    /// Acción destructiva.
    pub destructivo: Rgb,
    /// Fondo del escritorio (detrás de las ventanas).
    pub escritorio: Rgb,
    /// `true` si es la variante oscura.
    pub oscura: bool,
}

impl Paleta {
    pub const fn clara() -> Self {
        Self {
            fondo: Rgb::new(248, 248, 249),
            vista: Rgb::new(255, 255, 255),
            cabecera: Rgb::new(236, 236, 238),
            cabecera_inactiva: Rgb::new(246, 246, 247),
            texto: Rgb::new(36, 36, 40),
            texto_tenue: Rgb::new(118, 118, 126),
            acento: Rgb::new(224, 108, 0),
            // Sobre naranja se lee mejor en negro.
            sobre_acento: Rgb::new(16, 16, 16),
            destructivo: Rgb::new(212, 38, 52),
            escritorio: Rgb::new(214, 218, 224),
            oscura: false,
        }
    }

    pub const fn oscura() -> Self {
        Self {
            fondo: Rgb::new(36, 36, 39),
            vista: Rgb::new(29, 29, 32),
            cabecera: Rgb::new(48, 48, 52),
            cabecera_inactiva: Rgb::new(38, 38, 41),
            texto: Rgb::new(242, 242, 245),
            texto_tenue: Rgb::new(154, 154, 162),
            acento: Rgb::new(245, 130, 30),
            sobre_acento: Rgb::new(16, 16, 16),
            destructivo: Rgb::new(232, 74, 86),
            escritorio: Rgb::new(20, 20, 23),
            oscura: true,
        }
    }

    /// La oscura con el acento verde manzana fuerte en lugar del naranja (lo demás, igual).
    pub const fn verde() -> Self {
        let mut p = Self::oscura();
        p.acento = VERDE_MANZANA;
        p
    }

    /// Botón en reposo (texto al ~10 % sobre el fondo).
    pub const fn control(&self) -> Rgb { mezclar(self.texto, self.fondo, 26) }
    /// Botón bajo el puntero.
    pub const fn control_hover(&self) -> Rgb { mezclar(self.texto, self.fondo, 38) }
    /// La opacidad del resaltado (la matriz «Resaltado» de la tabla de ids, id 4).
    pub const fn alfa_resaltado(&self) -> u8 { if self.oscura { 52 } else { 44 } }
    /// La opacidad del filo del resaltado (el canto del vidrio).
    pub const fn alfa_filo_resaltado(&self) -> u8 { if self.oscura { 130 } else { 110 } }

    /// El resaltado de la opción bajo el puntero o el teclado en menús y desplegables: la matriz
    /// «Resaltado» (id 4, z 3: encima del contenido). Un velo del acento con opacidad, que se
    /// pinta **después** del texto: lo de abajo se ve a través, como un vidrio naranja.
    pub fn resaltar(&self, s: &Surface, r: motor::Rect, radio: u32) {
        s.vidrio_redondeado(r, radio, self.acento, self.alfa_resaltado(), self.alfa_filo_resaltado());
    }
    /// Botón presionado / activado.
    pub const fn control_presionado(&self) -> Rgb { mezclar(self.texto, self.fondo, 54) }
    /// Línea separadora y bordes finos.
    pub const fn borde(&self) -> Rgb {
        mezclar(self.texto, self.fondo, if self.oscura { 40 } else { 32 })
    }
    /// Riel de sliders / barras de progreso.
    pub const fn riel(&self) -> Rgb { mezclar(self.texto, self.fondo, 38) }
    /// La misma paleta con otro acento: la que usa un widget con color propio (`.color(c)`).
    /// Lo que cada widget pinta con el acento (la marca de la casilla, el lleno del
    /// deslizador, la aguja) sale de ese color; la letra encima, la que se lee sobre él.
    pub const fn con_acento(mut self, c: Rgb) -> Self {
        self.acento = c;
        self.sobre_acento = letra_sobre(c);
        self
    }

    /// Acento un poco más claro (hover sobre botón sugerido).
    pub const fn acento_hover(&self) -> Rgb { mezclar(Rgb::new(255, 255, 255), self.acento, 26) }
    /// Acento más oscuro (botón sugerido presionado).
    pub const fn acento_presionado(&self) -> Rgb { mezclar(Rgb::new(0, 0, 0), self.acento, 40) }
    /// Fila seleccionada en listas y menús (acento suave).
    pub const fn seleccion(&self) -> Rgb {
        mezclar(self.acento, self.vista, if self.oscura { 70 } else { 46 })
    }

    /// Los colores del código (el resaltado de los editores), sacados de esta paleta: cambian
    /// solos con el tema claro u oscuro.
    pub const fn codigo(&self) -> EsquemaCodigo {
        // Los tonos que la paleta no tiene (verde, naranja, violeta), mezclados con el texto
        // para que tengan el mismo peso que el resto.
        let (verde, naranja, violeta, ambar) = if self.oscura {
            (Rgb::new(110, 200, 120), Rgb::new(236, 152, 82), Rgb::new(196, 132, 236), Rgb::new(232, 176, 60))
        } else {
            (Rgb::new(30, 128, 50), Rgb::new(184, 90, 20), Rgb::new(130, 60, 180), Rgb::new(170, 110, 0))
        };
        EsquemaCodigo {
            normal: self.texto,
            clave: self.acento,
            tipo: mezclar(self.acento, self.texto, 110),
            funcion: mezclar(violeta, self.texto, 150),
            cadena: mezclar(verde, self.texto, 200),
            numero: mezclar(naranja, self.texto, 200),
            comentario: self.texto_tenue,
            operador: mezclar(self.texto, self.texto_tenue, 160),
            especial: mezclar(self.destructivo, self.texto, 170),
            error: self.destructivo,
            aviso: ambar,
        }
    }
}

/// Los colores del código, por clase de palabra. Salen del tema ([`Paleta::codigo`]); una app
/// puede armar el suyo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EsquemaCodigo {
    pub normal: Rgb,
    /// Palabras clave (`fn`, `if`; en G-code, las G).
    pub clave: Rgb,
    /// Tipos (`u32`, `Self`; en G-code, F, S y T).
    pub tipo: Rgb,
    /// Nombres de funciones (antes de un paréntesis).
    pub funcion: Rgb,
    pub cadena: Rgb,
    pub numero: Rgb,
    pub comentario: Rgb,
    pub operador: Rgb,
    /// Lo especial de cada lenguaje (macros; en G-code, las M).
    pub especial: Rgb,
    /// Subrayado de errores.
    pub error: Rgb,
    /// Subrayado de avisos.
    pub aviso: Rgb,
}

// ══════════════════════════════════════════════════════════════════════════════
// 2. ÍCONOS SIMBÓLICOS
// ══════════════════════════════════════════════════════════════════════════════
//
// Cada ícono vive en una grilla de 16×16. Las coordenadas se escriben en
// "medios" (0..=32, medio píxel de grilla) y se guardan en unidades U = 1/256
// del lado del ícono. El dibujo calcula, por píxel, la distancia a cada trazo
// y la convierte en cobertura: bordes suaves a cualquier tamaño.

/// Unidades internas por medio de grilla.
const M: i16 = 8;
/// Semigrosor del trazo en U (≈ 1,75 px a 16 px).
const SEMI_TRAZO: i32 = 14;

/// Primitiva de un ícono.
#[derive(Copy, Clone, Debug)]
pub enum Trazo {
    /// Segmento con extremos redondeados.
    Linea(i16, i16, i16, i16),
    /// Circunferencia (solo el contorno).
    Anillo(i16, i16, i16),
    /// Círculo relleno.
    Disco(i16, i16, i16),
}

const fn l(x0: i16, y0: i16, x1: i16, y1: i16) -> Trazo { Trazo::Linea(x0 * M, y0 * M, x1 * M, y1 * M) }
const fn o(cx: i16, cy: i16, r: i16) -> Trazo { Trazo::Anillo(cx * M, cy * M, r * M) }
const fn d(cx: i16, cy: i16, r: i16) -> Trazo { Trazo::Disco(cx * M, cy * M, r * M) }

/// El cangrejo: cuerpo ancho, ojos en sus palitos, dos pinzas abiertas y cuatro patas.
const T_CANGREJO: &[Trazo] = &[
    d(16, 20, 6), d(11, 21, 4), d(21, 21, 4),
    l(13, 15, 12, 10), l(19, 15, 20, 10), d(12, 9, 2), d(20, 9, 2),
    l(8, 18, 5, 13), l(5, 13, 2, 8), l(5, 13, 8, 9),
    l(24, 18, 27, 13), l(27, 13, 30, 8), l(27, 13, 24, 9),
    l(8, 23, 3, 26), l(10, 25, 6, 29),
    l(24, 23, 29, 26), l(22, 25, 26, 29),
];

const T_CERRAR: &[Trazo] = &[l(10, 10, 22, 22), l(22, 10, 10, 22)];
const T_MINIMIZAR: &[Trazo] = &[l(10, 21, 22, 21)];
const T_MAXIMIZAR: &[Trazo] = &[l(10, 10, 22, 10), l(22, 10, 22, 22), l(22, 22, 10, 22), l(10, 22, 10, 10)];
const T_RESTAURAR: &[Trazo] = &[
                l(9, 13, 19, 13), l(19, 13, 19, 23), l(19, 23, 9, 23), l(9, 23, 9, 13),
                l(13, 9, 23, 9), l(23, 9, 23, 19),
            ];
const T_MENU: &[Trazo] = &[l(7, 10, 25, 10), l(7, 16, 25, 16), l(7, 22, 25, 22)];
const T_BUSCAR: &[Trazo] = &[o(14, 14, 7), l(19, 19, 25, 25)];
const T_ATRAS: &[Trazo] = &[l(19, 8, 11, 16), l(11, 16, 19, 24)];
const T_ADELANTE: &[Trazo] = &[l(13, 8, 21, 16), l(21, 16, 13, 24)];
const T_ARRIBA: &[Trazo] = &[l(8, 19, 16, 11), l(16, 11, 24, 19)];
const T_ABAJO: &[Trazo] = &[l(8, 13, 16, 21), l(16, 21, 24, 13)];
const T_MARCA: &[Trazo] = &[l(7, 17, 13, 23), l(13, 23, 25, 10)];
const T_MAS: &[Trazo] = &[l(16, 8, 16, 24), l(8, 16, 24, 16)];
const T_MENOS: &[Trazo] = &[l(8, 16, 24, 16)];
// Los triángulos llenos: trazos paralelos que se achican.
const T_TRIANGULO_ABAJO: &[Trazo] = &[l(10, 12, 22, 12), l(12, 14, 20, 14), l(14, 16, 18, 16), l(15, 18, 17, 18)];
const T_TRIANGULO_DERECHA: &[Trazo] = &[l(12, 10, 12, 22), l(14, 12, 14, 20), l(16, 14, 16, 18), l(18, 15, 18, 17)];
const T_AJUSTES: &[Trazo] = &[
                l(6, 10, 26, 10), l(6, 22, 26, 22),
                d(11, 10, 3), d(21, 22, 3),
            ];
const T_CARPETA: &[Trazo] = &[
                l(5, 9, 13, 9), l(13, 9, 16, 12), l(16, 12, 27, 12),
                l(27, 12, 27, 25), l(27, 25, 5, 25), l(5, 25, 5, 9),
                l(5, 15, 27, 15),
            ];
const T_DOCUMENTO: &[Trazo] = &[
                l(8, 5, 18, 5), l(18, 5, 24, 11), l(24, 11, 24, 27),
                l(24, 27, 8, 27), l(8, 27, 8, 5),
                l(18, 5, 18, 11), l(18, 11, 24, 11),
                l(12, 17, 20, 17), l(12, 22, 20, 22),
            ];
const T_INICIO: &[Trazo] = &[
                l(5, 15, 16, 6), l(16, 6, 27, 15),
                l(9, 13, 9, 26), l(9, 26, 23, 26), l(23, 26, 23, 13),
                l(14, 26, 14, 20), l(14, 20, 18, 20), l(18, 20, 18, 26),
            ];
const T_INFO: &[Trazo] = &[o(16, 16, 11), d(16, 10, 2), l(16, 15, 16, 22)];
const T_ADVERTENCIA: &[Trazo] = &[
                l(16, 5, 27, 25), l(27, 25, 5, 25), l(5, 25, 16, 5),
                l(16, 12, 16, 18), d(16, 22, 2),
            ];
const T_MALLA: &[Trazo] = &[
                l(6, 6, 26, 6), l(6, 16, 26, 16), l(6, 26, 26, 26),
                l(6, 6, 6, 26), l(16, 6, 16, 26), l(26, 6, 26, 26),
            ];

const T_REPRODUCIR: &[Trazo] = &[l(11, 8, 11, 24), l(11, 8, 24, 16), l(24, 16, 11, 24), l(13, 12, 13, 20), l(13, 12, 20, 16), l(20, 16, 13, 20)];
/// Un círculo abierto arriba (de 40° a 320°, en catorce tramos, en octavos de la grilla para
/// que quede redondo) y la raya que entra por el hueco.
const T_ENCENDER: &[Trazo] = &[
                Trazo::Linea(179, 75, 197, 96), Trazo::Linea(197, 96, 207, 122),
                Trazo::Linea(207, 122, 207, 150), Trazo::Linea(207, 150, 197, 176),
                Trazo::Linea(197, 176, 179, 197), Trazo::Linea(179, 197, 155, 211),
                Trazo::Linea(155, 211, 128, 216), Trazo::Linea(128, 216, 101, 211),
                Trazo::Linea(101, 211, 77, 197), Trazo::Linea(77, 197, 59, 176),
                Trazo::Linea(59, 176, 49, 150), Trazo::Linea(49, 150, 49, 122),
                Trazo::Linea(49, 122, 59, 96), Trazo::Linea(59, 96, 77, 75),
                l(16, 4, 16, 15),
];
const T_PAUSA: &[Trazo] = &[l(11, 8, 11, 24), l(21, 8, 21, 24)];
const T_DETENER: &[Trazo] = &[l(9, 9, 23, 9), l(23, 9, 23, 23), l(23, 23, 9, 23), l(9, 23, 9, 9), l(13, 13, 19, 13), l(13, 16, 19, 16), l(13, 19, 19, 19)];
const T_PASO: &[Trazo] = &[l(8, 9, 18, 16), l(18, 16, 8, 23), l(8, 23, 8, 9), l(23, 9, 23, 23)];
const T_AL_INICIO: &[Trazo] = &[l(9, 9, 9, 23), l(24, 9, 14, 16), l(14, 16, 24, 23), l(24, 23, 24, 9)];
const T_GUARDAR: &[Trazo] = &[
                l(7, 6, 22, 6), l(22, 6, 26, 10), l(26, 10, 26, 26), l(26, 26, 7, 26), l(7, 26, 7, 6),
                l(11, 6, 11, 12), l(11, 12, 20, 12), l(20, 12, 20, 6),
                l(11, 26, 11, 19), l(11, 19, 22, 19), l(22, 19, 22, 26),
            ];
const T_EXPORTAR: &[Trazo] = &[
                l(16, 5, 16, 19), l(10, 11, 16, 5), l(16, 5, 22, 11),
                l(7, 17, 7, 26), l(7, 26, 25, 26), l(25, 26, 25, 17),
            ];

/// Íconos disponibles. Todos monocromo: se tiñen con el color que se pida.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Icono {
    Cerrar,
    Minimizar,
    Maximizar,
    Restaurar,
    Menu,
    Buscar,
    Atras,
    Adelante,
    Arriba,
    Abajo,
    Marca,
    Mas,
    Menos,
    Ajustes,
    Carpeta,
    Documento,
    Inicio,
    Info,
    Advertencia,
    Malla,
    Reproducir,
    Pausa,
    Detener,
    Paso,
    AlInicio,
    Guardar,
    Exportar,
    /// Triángulo lleno hacia abajo (una carpeta abierta, un menú que despliega).
    TrianguloAbajo,
    /// Triángulo lleno hacia la derecha (una carpeta cerrada).
    TrianguloDerecha,
    /// Un cangrejo (los archivos y proyectos de Rust).
    Cangrejo,
    /// El de encendido de los aparatos.
    Encender,
}

impl Icono {
    pub const TODOS: [Icono; 31] = [
        Icono::Cerrar, Icono::Minimizar, Icono::Maximizar, Icono::Restaurar, Icono::Menu,
        Icono::Buscar, Icono::Atras, Icono::Adelante, Icono::Arriba, Icono::Abajo,
        Icono::Marca, Icono::Mas, Icono::Menos, Icono::Ajustes, Icono::Carpeta,
        Icono::Documento, Icono::Inicio, Icono::Info, Icono::Advertencia, Icono::Malla,
        Icono::Reproducir, Icono::Pausa, Icono::Detener, Icono::Paso, Icono::AlInicio,
        Icono::Guardar, Icono::Exportar,
        Icono::TrianguloAbajo, Icono::TrianguloDerecha, Icono::Cangrejo, Icono::Encender,
    ];

    /// El ícono de un número del catálogo de íconos (`rustgraph_catalogo::icono`): el lugar en
    /// [`Icono::TODOS`] más uno (el 0 es «ninguno»). `None` si no hay ícono con ese número.
    pub const fn de_numero(n: u8) -> Option<Icono> {
        if n == 0 || n as usize > Icono::TODOS.len() {
            return None;
        }
        Some(Icono::TODOS[n as usize - 1])
    }

    /// Trazos del ícono en la grilla de 16×16.
    pub const fn trazos(self) -> &'static [Trazo] {
        match self {
            Icono::Cerrar => T_CERRAR,
            Icono::Minimizar => T_MINIMIZAR,
            Icono::Maximizar => T_MAXIMIZAR,
            Icono::Restaurar => T_RESTAURAR,
            Icono::Menu => T_MENU,
            Icono::Buscar => T_BUSCAR,
            Icono::Atras => T_ATRAS,
            Icono::Adelante => T_ADELANTE,
            Icono::Arriba => T_ARRIBA,
            Icono::Abajo => T_ABAJO,
            Icono::TrianguloAbajo => T_TRIANGULO_ABAJO,
            Icono::TrianguloDerecha => T_TRIANGULO_DERECHA,
            Icono::Cangrejo => T_CANGREJO,
            Icono::Encender => T_ENCENDER,
            Icono::Marca => T_MARCA,
            Icono::Mas => T_MAS,
            Icono::Menos => T_MENOS,
            Icono::Ajustes => T_AJUSTES,
            Icono::Carpeta => T_CARPETA,
            Icono::Documento => T_DOCUMENTO,
            Icono::Inicio => T_INICIO,
            Icono::Info => T_INFO,
            Icono::Advertencia => T_ADVERTENCIA,
            Icono::Malla => T_MALLA,
            Icono::Reproducir => T_REPRODUCIR,
            Icono::Pausa => T_PAUSA,
            Icono::Detener => T_DETENER,
            Icono::Paso => T_PASO,
            Icono::AlInicio => T_AL_INICIO,
            Icono::Guardar => T_GUARDAR,
            Icono::Exportar => T_EXPORTAR,
        }
    }

    /// Dibuja el ícono en un cuadrado de `lado` px con esquina en `(x, y)`.
    pub fn dibujar(self, s: &Surface, x: i32, y: i32, lado: u32, color: Rgb) {
        dibujar_trazos(s, self.trazos(), x, y, lado, color);
    }

    /// Dibuja el ícono centrado en `(cx, cy)`.
    pub fn dibujar_centrado(self, s: &Surface, cx: i32, cy: i32, lado: u32, color: Rgb) {
        self.dibujar(s, cx - lado as i32 / 2, cy - lado as i32 / 2, lado, color);
    }
}

/// Distancia (en U) del punto `p` al segmento `a`–`b`.
fn dist_segmento(px: i64, py: i64, ax: i64, ay: i64, bx: i64, by: i64) -> i64 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len2 = vx * vx + vy * vy;
    let (qx, qy) = if len2 == 0 {
        (ax, ay)
    } else {
        let t = (wx * vx + wy * vy).clamp(0, len2);
        (ax + vx * t / len2, ay + vy * t / len2)
    };
    let ex = px - qx;
    let ey = py - qy;
    isqrt64((ex * ex + ey * ey) as u64) as i64
}

/// Rasteriza una lista de trazos (grilla 16×16) en un cuadrado de `lado` px.
pub fn dibujar_trazos(s: &Surface, trazos: &[Trazo], x: i32, y: i32, lado: u32, color: Rgb) {
    if lado == 0 { return; }
    let n = lado as i64;
    for py in 0..lado as i32 {
        for px in 0..lado as i32 {
            // Centro del píxel en unidades U (256 U = lado del ícono).
            let ux = ((px as i64 * 2 + 1) * 128) / n;
            let uy = ((py as i64 * 2 + 1) * 128) / n;
            let mut a: u8 = 0;
            for t in trazos {
                // Distancia firmada al borde de la primitiva, en U.
                let du = match *t {
                    Trazo::Linea(x0, y0, x1, y1) =>
                        dist_segmento(ux, uy, x0 as i64, y0 as i64, x1 as i64, y1 as i64) - SEMI_TRAZO as i64,
                    Trazo::Anillo(cx, cy, r) => {
                        let ex = ux - cx as i64;
                        let ey = uy - cy as i64;
                        (isqrt64((ex * ex + ey * ey) as u64) as i64 - r as i64).abs() - SEMI_TRAZO as i64
                    }
                    Trazo::Disco(cx, cy, r) => {
                        let ex = ux - cx as i64;
                        let ey = uy - cy as i64;
                        isqrt64((ex * ex + ey * ey) as u64) as i64 - r as i64
                    }
                };
                // U → 1/16 px: 1 U = lado/256 px.
                let d16 = (du * n / 16).clamp(-1024, 1024) as i32;
                let c = cobertura16(d16);
                if c > a { a = c; }
                if a == 255 { break; }
            }
            if a > 0 {
                s.blend_pixel(x + px, y + py, color, a);
            }
        }
    }
}

// ══════════════════════════════════════════════════════════════════════════════
// 3. TESTS
// ══════════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;

    fn superficie(buf: &mut [u32], w: u32, h: u32) -> Surface {
        unsafe { Surface::new(buf.as_mut_ptr(), w, h, w, 16, 8, 0) }
    }

    #[test]
    fn el_tema_verde_es_el_oscuro_con_otro_acento() {
        let (o, v) = (Paleta::oscura(), Paleta::verde());
        assert_eq!(v.acento, VERDE_MANZANA);
        assert_ne!(v.acento, o.acento);
        // Todo lo demás, igual.
        for (a, b) in [(v.fondo, o.fondo), (v.vista, o.vista), (v.cabecera, o.cabecera), (v.texto, o.texto), (v.texto_tenue, o.texto_tenue), (v.destructivo, o.destructivo), (v.sobre_acento, o.sobre_acento)] {
            assert_eq!(a, b);
        }
        assert!(v.oscura);
        // Fuerte, no pastel: mucho verde, poco rojo y casi nada de azul.
        let g = VERDE_MANZANA;
        assert!(g.g > 180 && g.r < 140 && g.b < 60, "{g:?}");
        // Se pasa por los tres y se vuelve; cada nombre da su tema.
        let mut t = Tema::Oscuro;
        for _ in 0..3 {
            assert_eq!(Tema::de_nombre(t.nombre()), Some(t));
            t = t.siguiente();
        }
        assert_eq!(t, Tema::Oscuro);
        assert_eq!(Tema::Verde.paleta().acento, VERDE_MANZANA);
        assert_eq!(Tema::de_nombre("rosa"), None);
    }

    #[test]
    fn mezclar_extremos() {
        let a = Rgb::new(255, 0, 0);
        let b = Rgb::new(0, 0, 255);
        assert_eq!(mezclar(a, b, 255).r, 255);
        assert_eq!(mezclar(a, b, 0).b, 255);
    }

    #[test]
    fn todos_los_iconos_pintan_algo_y_no_se_salen() {
        for ic in Icono::TODOS {
            let mut buf = vec![0u32; 40 * 40];
            let s = superficie(&mut buf, 40, 40);
            ic.dibujar(&s, 4, 4, 32, Rgb::new(255, 255, 255));
            let pintados = buf.iter().filter(|&&p| p != 0).count();
            assert!(pintados > 20, "{:?} casi vacío", ic);
            // Nada fuera del cuadrado 4..36
            for y in 0..40 { for x in 0..40 {
                if !(4..36).contains(&x) || !(4..36).contains(&y) {
                    assert_eq!(buf[y * 40 + x], 0, "{:?} se sale en {},{}", ic, x, y);
                }
            }}
        }
    }

    #[test]
    fn el_trazo_tiene_bordes_suaves() {
        let mut buf = vec![0u32; 32 * 32];
        let s = superficie(&mut buf, 32, 32);
        Icono::Buscar.dibujar(&s, 0, 0, 32, Rgb::new(255, 255, 255));
        let intermedios = buf.iter().filter(|&&p| { let v = p & 0xff; v > 0 && v < 255 }).count();
        assert!(intermedios > 10);
    }
}
