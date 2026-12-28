//! Íconos de la cinta, el árbol y las barras: trazos en la grilla de
//! [`rustgraph_aspecto`] (coordenadas en medios, 0..=32), en dos tonos: la
//! base en el color del texto y los detalles en el de acento (lo que la
//! herramienta crea o sobre lo que actúa).

use rustgraph_aspecto::{dibujar_trazos, Icono, Trazo};
use rustgraph_render::{Rgb, Surface};

/// Unidades internas por medio de grilla (igual que en `rustgraph_aspecto`).
const M: i16 = 8;

const fn l(x0: i16, y0: i16, x1: i16, y1: i16) -> Trazo {
    Trazo::Linea(x0 * M, y0 * M, x1 * M, y1 * M)
}
const fn o(cx: i16, cy: i16, r: i16) -> Trazo {
    Trazo::Anillo(cx * M, cy * M, r * M)
}
const fn d(cx: i16, cy: i16, r: i16) -> Trazo {
    Trazo::Disco(cx * M, cy * M, r * M)
}

/// Ícono en dos tonos.
#[derive(Copy, Clone)]
pub struct Ico {
    pub base: &'static [Trazo],
    pub acento: &'static [Trazo],
}

impl Ico {
    const fn de(base: &'static [Trazo], acento: &'static [Trazo]) -> Self {
        Self { base, acento }
    }
    const fn sistema(i: Icono) -> Self {
        Self { base: i.trazos(), acento: &[] }
    }

    /// Dibuja el ícono centrado en `(cx, cy)` en un cuadrado de `lado` px.
    pub fn dibujar(&self, s: &Surface, cx: i32, cy: i32, lado: u32, base: Rgb, acento: Rgb) {
        let (x, y) = (cx - lado as i32 / 2, cy - lado as i32 / 2);
        dibujar_trazos(s, self.base, x, y, lado, base);
        dibujar_trazos(s, self.acento, x, y, lado, acento);
    }
}

// ── Croquis ──────────────────────────────────────────────────────────

pub const ELEGIR: Ico = Ico::de(
    &[l(9, 5, 9, 25), l(9, 25, 14, 20), l(14, 20, 18, 27), l(18, 27, 21, 26), l(21, 26, 17, 19), l(17, 19, 24, 19), l(24, 19, 9, 5)],
    &[],
);
pub const LINEA: Ico = Ico::de(&[l(7, 25, 25, 7)], &[d(7, 25, 3), d(25, 7, 3)]);
pub const RECTANGULO: Ico = Ico::de(&[l(6, 9, 26, 9), l(26, 9, 26, 23), l(26, 23, 6, 23), l(6, 23, 6, 9)], &[d(6, 23, 3), d(26, 9, 3)]);
pub const CIRCULO: Ico = Ico::de(&[o(16, 16, 10)], &[d(16, 16, 2), l(16, 16, 26, 16)]);
pub const ARCO: Ico = Ico::de(
    &[l(27, 21, 26, 15), l(26, 15, 22, 11), l(22, 11, 16, 9), l(16, 9, 10, 11), l(10, 11, 6, 15), l(6, 15, 5, 21)],
    &[d(16, 21, 2), d(27, 21, 3), d(5, 21, 3)],
);
pub const PUNTO: Ico = Ico::de(&[l(16, 5, 16, 10), l(16, 22, 16, 27), l(5, 16, 10, 16), l(22, 16, 27, 16)], &[d(16, 16, 4)]);
pub const TEXTO: Ico = Ico::de(&[l(7, 26, 15, 6), l(15, 6, 17, 6), l(17, 6, 25, 26)], &[l(10, 19, 22, 19)]);
pub const RECORTAR: Ico = Ico::de(&[o(9, 23, 4), o(23, 23, 4), l(11, 20, 21, 5), l(21, 20, 11, 5)], &[d(16, 13, 2)]);
pub const EMPALME: Ico = Ico::de(
    &[l(6, 27, 6, 17), l(17, 6, 27, 6)],
    &[l(6, 17, 7, 12), l(7, 12, 10, 9), l(10, 9, 13, 7), l(13, 7, 17, 6)],
);
pub const CHAFLAN: Ico = Ico::de(&[l(6, 27, 6, 15), l(15, 6, 27, 6)], &[l(6, 15, 15, 6)]);
pub const EQUIDISTANCIA: Ico = Ico::de(&[l(7, 27, 7, 7), l(7, 7, 27, 7)], &[l(14, 27, 14, 14), l(14, 14, 27, 14)]);
pub const CONSTRUCCION: Ico = Ico::de(&[l(6, 26, 9, 23), l(13, 19, 16, 16), l(20, 12, 23, 9)], &[d(6, 26, 2), d(26, 6, 2)]);
pub const BORRAR: Ico = Ico::de(&[l(9, 9, 23, 23), l(23, 9, 9, 23)], &[]);
/// La agarradera de un panel: dos columnas de puntos.
pub const AGARRE: Ico = Ico::de(&[d(12, 8, 2), d(20, 8, 2), d(12, 13, 2), d(20, 13, 2), d(12, 19, 2), d(20, 19, 2), d(12, 24, 2), d(20, 24, 2)], &[]);
pub const MOVER: Ico = Ico::de(
    &[
        l(16, 5, 16, 27), l(5, 16, 27, 16),
        l(12, 9, 16, 5), l(16, 5, 20, 9), l(12, 23, 16, 27), l(16, 27, 20, 23),
        l(9, 12, 5, 16), l(5, 16, 9, 20), l(23, 12, 27, 16), l(27, 16, 23, 20),
    ],
    &[d(16, 16, 3)],
);
pub const COPIAR: Ico = Ico::de(
    &[l(6, 11, 20, 11), l(20, 11, 20, 26), l(20, 26, 6, 26), l(6, 26, 6, 11)],
    &[l(12, 6, 26, 6), l(26, 6, 26, 21), l(26, 21, 23, 21), l(12, 6, 12, 8)],
);
pub const ROTAR: Ico = Ico::de(
    &[l(26, 16, 23, 9), l(23, 9, 16, 6), l(16, 6, 9, 9), l(9, 9, 6, 16), l(6, 16, 9, 23), l(9, 23, 16, 26), l(16, 26, 22, 24)],
    &[l(22, 24, 18, 21), l(22, 24, 19, 28), d(16, 16, 2)],
);
pub const ESPEJO: Ico = Ico::de(
    &[l(13, 9, 13, 24), l(13, 24, 4, 24), l(4, 24, 13, 9), l(19, 9, 19, 24), l(19, 24, 28, 24), l(28, 24, 19, 9)],
    &[l(16, 3, 16, 6), l(16, 10, 16, 13), l(16, 17, 16, 20), l(16, 24, 16, 27)],
);
pub const MATRIZ_RECT: Ico = Ico::de(
    &[o(16, 8, 3), o(24, 8, 3), o(16, 16, 3), o(24, 16, 3), o(8, 16, 3), o(8, 24, 3), o(16, 24, 3), o(24, 24, 3)],
    &[d(8, 8, 4)],
);
pub const MATRIZ_CIRC: Ico = Ico::de(&[o(7, 11, 3), o(7, 21, 3), o(16, 26, 3), o(25, 21, 3), o(25, 11, 3), d(16, 16, 1)], &[d(16, 6, 4)]);
pub const COTA: Ico = Ico::de(
    &[l(4, 22, 14, 28), l(18, 4, 28, 14)],
    &[l(9, 19, 19, 9), l(9, 19, 10, 14), l(9, 19, 14, 18), l(19, 9, 14, 10), l(19, 9, 18, 14)],
);
pub const COTA_H: Ico = Ico::de(
    &[l(6, 9, 6, 27), l(26, 9, 26, 27)],
    &[l(6, 15, 26, 15), l(6, 15, 10, 11), l(6, 15, 10, 19), l(26, 15, 22, 11), l(26, 15, 22, 19)],
);
pub const COTA_V: Ico = Ico::de(
    &[l(9, 6, 27, 6), l(9, 26, 27, 26)],
    &[l(15, 6, 15, 26), l(15, 6, 11, 10), l(15, 6, 19, 10), l(15, 26, 11, 22), l(15, 26, 19, 22)],
);

// Relaciones.
pub const HORIZONTAL: Ico = Ico::de(&[l(10, 5, 10, 14), l(22, 5, 22, 14), l(10, 10, 22, 10)], &[l(5, 22, 27, 22), d(5, 22, 2), d(27, 22, 2)]);
pub const VERTICAL: Ico = Ico::de(&[l(5, 9, 9, 19), l(9, 19, 13, 9)], &[l(22, 5, 22, 27), d(22, 5, 2), d(22, 27, 2)]);
pub const PARALELO: Ico = Ico::de(&[l(15, 27, 25, 7)], &[l(7, 25, 17, 5)]);
pub const PERPENDICULAR: Ico = Ico::de(&[l(5, 26, 27, 26), l(16, 21, 21, 21), l(21, 21, 21, 26)], &[l(16, 26, 16, 5)]);
pub const IGUAL: Ico = Ico::de(&[l(7, 12, 25, 12)], &[l(7, 21, 25, 21)]);
pub const TANGENTE: Ico = Ico::de(&[o(15, 19, 8)], &[l(3, 11, 29, 11)]);
pub const CONCENTRICO: Ico = Ico::de(&[o(16, 16, 11)], &[o(16, 16, 5), d(16, 16, 1)]);
pub const COINCIDENTE: Ico = Ico::de(&[l(5, 25, 16, 14), l(16, 14, 27, 23)], &[d(16, 14, 4)]);
pub const PUNTO_MEDIO: Ico = Ico::de(&[l(4, 22, 28, 22), l(12, 9, 16, 14), l(16, 14, 20, 9)], &[d(16, 22, 3)]);
pub const SIMETRICO: Ico = Ico::de(&[d(7, 16, 3), d(25, 16, 3)], &[l(16, 4, 16, 8), l(16, 12, 16, 20), l(16, 24, 16, 28)]);
pub const FIJAR: Ico = Ico::de(
    &[
        l(8, 15, 24, 15), l(24, 15, 24, 27), l(24, 27, 8, 27), l(8, 27, 8, 15),
        l(11, 15, 11, 10), l(11, 10, 13, 7), l(13, 7, 16, 6), l(16, 6, 19, 7), l(19, 7, 21, 10), l(21, 10, 21, 15),
    ],
    &[d(16, 21, 2)],
);

// ── Pieza y vistas ───────────────────────────────────────────────────

/// Caja en perspectiva (base de extruir y cortar).
const CAJA: &[Trazo] = &[
    l(5, 17, 19, 17), l(19, 17, 19, 29), l(19, 29, 5, 29), l(5, 29, 5, 17),
    l(5, 17, 11, 11), l(19, 17, 25, 11), l(11, 11, 25, 11), l(25, 11, 25, 23), l(25, 23, 19, 29),
];
pub const EXTRUIR: Ico = Ico::de(CAJA, &[l(15, 21, 15, 3), l(11, 7, 15, 3), l(15, 3, 19, 7)]);
pub const CORTAR: Ico = Ico::de(CAJA, &[l(15, 3, 15, 21), l(11, 17, 15, 21), l(15, 21, 19, 17)]);
pub const ALREDEDOR: Ico = Ico::de(&[l(4, 6, 28, 6), l(28, 6, 28, 26), l(28, 26, 4, 26), l(4, 26, 4, 6)], &[o(16, 16, 6), d(16, 16, 2)]);
/// Relieve: un domo sobre la cara.
/// Imagen: el cuadro con un cerro y el sol.
pub const IMAGEN: Ico = Ico::de(
    &[l(4, 6, 28, 6), l(28, 6, 28, 26), l(28, 26, 4, 26), l(4, 26, 4, 6)],
    &[l(6, 24, 13, 14), l(13, 14, 18, 20), l(18, 20, 21, 17), l(21, 17, 26, 24), l(21, 9, 25, 9), l(23, 7, 23, 11)],
);
/// Contornos de una imagen: el cuadro con una figura cerrada.
pub const CONTORNOS_IMAGEN: Ico = Ico::de(
    &[l(4, 6, 28, 6), l(28, 6, 28, 26), l(28, 26, 4, 26), l(4, 26, 4, 6)],
    &[l(9, 17, 13, 10), l(13, 10, 19, 11), l(19, 11, 24, 16), l(24, 16, 20, 23), l(20, 23, 12, 22), l(12, 22, 9, 17)],
);
pub const RELIEVE: Ico = Ico::de(&[l(3, 26, 29, 26)], &[l(6, 26, 8, 18), l(8, 18, 12, 13), l(12, 13, 16, 11), l(16, 11, 20, 13), l(20, 13, 24, 18), l(24, 18, 26, 26)]);
pub const PLANO: Ico = Ico::de(&[l(4, 23, 12, 9), l(12, 9, 28, 9), l(28, 9, 20, 23), l(20, 23, 4, 23)], &[]);
pub const PLANO_ACTIVO: Ico = Ico::de(&[], &[l(4, 23, 12, 9), l(12, 9, 28, 9), l(28, 9, 20, 23), l(20, 23, 4, 23)]);

const CUBO_ARRIBA: [Trazo; 4] = [l(5, 10, 16, 4), l(16, 4, 27, 10), l(27, 10, 16, 16), l(16, 16, 5, 10)];
const CUBO_IZQ: [Trazo; 4] = [l(5, 10, 16, 16), l(16, 16, 16, 28), l(16, 28, 5, 22), l(5, 22, 5, 10)];
const CUBO_DER: [Trazo; 4] = [l(27, 10, 16, 16), l(16, 16, 16, 28), l(16, 28, 27, 22), l(27, 22, 27, 10)];
const CUBO: &[Trazo] = &[
    l(5, 10, 16, 4), l(16, 4, 27, 10), l(27, 10, 27, 22), l(27, 22, 16, 28), l(16, 28, 5, 22), l(5, 22, 5, 10),
    l(5, 10, 16, 16), l(16, 16, 27, 10), l(16, 16, 16, 28),
];
pub const ISOMETRICA: Ico = Ico::de(CUBO, &[]);
pub const SUPERIOR: Ico = Ico::de(CUBO, &CUBO_ARRIBA);
pub const FRONTAL: Ico = Ico::de(CUBO, &CUBO_IZQ);
pub const LATERAL: Ico = Ico::de(CUBO, &CUBO_DER);
/// Las caras de atrás del cubo (las que no se ven): cada una comparte el vértice escondido, que
/// en el dibujo cae sobre el de adelante (16, 16).
const CUBO_ABAJO: [Trazo; 4] = [l(5, 22, 16, 28), l(16, 28, 27, 22), l(27, 22, 16, 16), l(16, 16, 5, 22)];
const CUBO_FONDO: [Trazo; 4] = [l(16, 4, 27, 10), l(27, 10, 27, 22), l(27, 22, 16, 16), l(16, 16, 16, 4)];
const CUBO_IZQ_ATRAS: [Trazo; 4] = [l(5, 10, 16, 4), l(16, 4, 16, 16), l(16, 16, 5, 22), l(5, 22, 5, 10)];
pub const INFERIOR: Ico = Ico::de(CUBO, &CUBO_ABAJO);
pub const FONDO: Ico = Ico::de(CUBO, &CUBO_FONDO);
pub const LATERAL_IZQ: Ico = Ico::de(CUBO, &CUBO_IZQ_ATRAS);
pub const PIEZA: Ico = Ico::de(CUBO, &CUBO_ARRIBA);
/// Aristas de atrás del cubo (las que no se ven).
const CUBO_ATRAS: [Trazo; 3] = [l(16, 22, 5, 16), l(16, 22, 27, 16), l(16, 22, 16, 10)];
const CUBO_ATRAS_PUNTEADO: [Trazo; 6] = [l(16, 22, 13, 20), l(9, 18, 6, 16), l(16, 22, 19, 20), l(23, 18, 26, 16), l(16, 22, 16, 19), l(16, 15, 16, 12)];
/// Cara de arriba rayada (se ve llena).
const CUBO_LLENO: [Trazo; 3] = [l(9, 8, 20, 14), l(12, 6, 23, 12), l(9, 12, 16, 16)];
pub const VISTA_SOLIDO: Ico = Ico::de(CUBO, &CUBO_LLENO);
pub const VISTA_TRANSPARENTE: Ico = Ico::de(CUBO, &CUBO_ATRAS_PUNTEADO);
pub const VISTA_ALAMBRE: Ico = Ico::de(CUBO, &CUBO_ATRAS);
pub const ENCUADRAR: Ico = Ico::de(
    &[
        l(5, 5, 5, 11), l(5, 5, 11, 5), l(27, 5, 21, 5), l(27, 5, 27, 11),
        l(5, 27, 5, 21), l(5, 27, 11, 27), l(27, 27, 21, 27), l(27, 27, 27, 21),
    ],
    &[l(11, 11, 21, 11), l(21, 11, 21, 21), l(21, 21, 11, 21), l(11, 21, 11, 11)],
);
pub const CROQUIS: Ico = Ico::de(
    &[l(5, 7, 21, 7), l(21, 7, 21, 13), l(5, 7, 5, 27), l(5, 27, 13, 27)],
    &[l(13, 24, 26, 11), l(26, 11, 29, 14), l(29, 14, 16, 27), l(16, 27, 12, 28), l(12, 28, 13, 24)],
);
/// Croquis sobre una cara: lápiz sobre la tapa de una caja.
pub const CROQUIS_CARA: Ico = Ico::de(
    &[l(4, 20, 14, 14), l(14, 14, 28, 14), l(28, 14, 18, 20), l(18, 20, 4, 20), l(4, 20, 4, 27), l(18, 20, 18, 27), l(28, 14, 28, 21), l(4, 27, 18, 27), l(18, 27, 28, 21)],
    &[l(13, 17, 24, 4), l(24, 4, 27, 7), l(27, 7, 16, 19), l(16, 19, 12, 20), l(12, 20, 13, 17)],
);
/// Dos cuerpos que se superponen (combinar).
pub const COMBINAR: Ico = Ico::de(&[o(12, 16, 8)], &[o(20, 16, 8)]);
/// Caja cortada por un plano (dividir).
pub const DIVIDIR: Ico = Ico::de(CAJA, &[l(2, 22, 10, 14), l(10, 14, 30, 14), l(30, 14, 22, 22), l(22, 22, 2, 22)]);
/// Un cuerpo (en la carpeta del árbol).
pub const CUERPO: Ico = Ico::de(CAJA, &[]);
pub const ORIGEN: Ico = Ico::de(&[l(16, 16, 28, 16), l(16, 16, 16, 4)], &[d(16, 16, 3), l(16, 16, 7, 25)]);

// ── Proceso y simulación ─────────────────────────────────────────────

pub const MECANIZAR: Ico = Ico::de(
    &[
        l(13, 3, 19, 3), l(13, 3, 13, 12), l(19, 3, 19, 12), l(11, 12, 21, 12),
        l(11, 12, 11, 22), l(21, 12, 21, 22), l(11, 22, 16, 25), l(16, 25, 21, 22), l(11, 15, 21, 18), l(11, 19, 21, 22),
    ],
    &[l(3, 29, 29, 29), l(8, 25, 3, 29), l(24, 25, 29, 29)],
);
pub const HERRAMIENTAS: Ico = Ico::de(
    &[
        l(6, 4, 11, 4), l(6, 4, 6, 26), l(11, 4, 11, 26), l(6, 26, 8, 29), l(8, 29, 11, 26),
        l(6, 13, 11, 16), l(6, 18, 11, 21),
    ],
    &[l(19, 4, 26, 4), l(19, 4, 19, 22), l(26, 4, 26, 22), l(19, 22, 22, 26), l(22, 26, 26, 22), l(19, 12, 26, 15)],
);
pub const PROCESO: Ico = Ico::de(&[l(12, 8, 27, 8), l(12, 16, 27, 16), l(12, 24, 27, 24)], &[d(6, 8, 2), d(6, 16, 2), d(6, 24, 2)]);
const DOC: [Trazo; 5] = [l(7, 4, 20, 4), l(20, 4, 25, 9), l(25, 9, 25, 28), l(25, 28, 7, 28), l(7, 28, 7, 4)];
pub const GENERAR: Ico = Ico::de(
    &DOC,
    &[l(20, 13, 16, 11), l(16, 11, 12, 13), l(12, 13, 11, 17), l(11, 17, 12, 21), l(12, 21, 16, 23), l(16, 23, 20, 21), l(20, 21, 20, 18), l(20, 18, 16, 18)],
);
pub const IMPORTAR: Ico = Ico::de(&DOC, &[l(16, 9, 16, 22), l(11, 17, 16, 22), l(16, 22, 21, 17)]);
pub const USB: Ico = Ico::de(
    &[l(9, 13, 23, 13), l(23, 13, 23, 28), l(23, 28, 9, 28), l(9, 28, 9, 13), l(12, 4, 20, 4), l(12, 4, 12, 13), l(20, 4, 20, 13)],
    &[d(14, 8, 1), d(18, 8, 1)],
);
pub const RED: Ico = Ico::de(&[d(7, 25, 3), d(25, 25, 3), l(16, 9, 16, 17), l(7, 17, 25, 17), l(7, 17, 7, 22), l(25, 17, 25, 22)], &[d(16, 6, 4)]);
pub const REPRODUCIR: Ico = Ico::sistema(Icono::Reproducir);
pub const DETENER: Ico = Ico::sistema(Icono::Detener);
pub const PASO: Ico = Ico::sistema(Icono::Paso);
pub const AL_INICIO: Ico = Ico::sistema(Icono::AlInicio);

// ── Archivo y edición ────────────────────────────────────────────────

pub const NUEVO: Ico = Ico::sistema(Icono::Documento);
pub const ABRIR: Ico = Ico::sistema(Icono::Carpeta);
pub const GUARDAR: Ico = Ico::sistema(Icono::Guardar);
pub const DESHACER: Ico = Ico::de(
    &[l(8, 12, 20, 12), l(20, 12, 24, 14), l(24, 14, 26, 18), l(26, 18, 24, 22), l(24, 22, 20, 24), l(20, 24, 12, 24)],
    &[l(8, 12, 12, 8), l(8, 12, 12, 16)],
);
pub const REHACER: Ico = Ico::de(
    &[l(24, 12, 12, 12), l(12, 12, 8, 14), l(8, 14, 6, 18), l(6, 18, 8, 22), l(8, 22, 12, 24), l(12, 24, 20, 24)],
    &[l(24, 12, 20, 8), l(24, 12, 20, 16)],
);
/// Balanza (propiedades físicas).
pub const MASA: Ico = Ico::de(
    &[l(16, 4, 16, 26), l(9, 27, 23, 27), l(5, 9, 27, 9), l(5, 9, 2, 18), l(5, 9, 8, 18), l(27, 9, 24, 18), l(27, 9, 30, 18)],
    &[l(1, 18, 9, 18), l(23, 18, 31, 18), d(16, 6, 2)],
);
pub const ACEPTAR: Ico = Ico::de(&[l(7, 17, 13, 23), l(13, 23, 25, 9)], &[]);
pub const CANCELAR: Ico = Ico::de(&[l(9, 9, 23, 23), l(23, 9, 9, 23)], &[]);
pub const CAPA: Ico = Ico::de(
    &[l(4, 19, 16, 25), l(16, 25, 28, 19)],
    &[l(4, 13, 16, 7), l(16, 7, 28, 13), l(28, 13, 16, 19), l(16, 19, 4, 13)],
);

// ── Gestor de trayectorias ───────────────────────────────────────────

/// Recorrido en zigzag con la herramienta al final.
pub const TRAYECTORIAS: Ico = Ico::de(&[l(5, 7, 27, 7), l(27, 7, 27, 13), l(27, 13, 5, 13), l(5, 13, 5, 19), l(5, 19, 21, 19)], &[d(24, 22, 3), l(24, 25, 24, 28)]);
/// Varios tildes: elegir todas las operaciones.
pub const ELEGIR_TODAS: Ico = Ico::de(&[l(14, 8, 27, 8), l(14, 16, 27, 16), l(14, 24, 27, 24)], &[l(4, 8, 6, 10), l(6, 10, 10, 5), l(4, 16, 6, 18), l(6, 18, 10, 13), l(4, 24, 6, 26), l(6, 26, 10, 21)]);
/// Tilde y cruz: elegir las sucias.
pub const ELEGIR_SUCIAS: Ico = Ico::de(&[l(14, 10, 27, 10), l(14, 22, 27, 22)], &[l(4, 7, 10, 13), l(10, 7, 4, 13), l(4, 19, 10, 25), l(10, 19, 4, 25)]);
/// Flecha en círculo: regenerar.
pub const REGENERAR: Ico = Ico::de(&[l(26, 16, 24, 9), l(24, 9, 18, 5), l(18, 5, 11, 6), l(11, 6, 6, 11), l(6, 11, 6, 19), l(6, 19, 10, 25), l(10, 25, 17, 27), l(17, 27, 23, 24)], &[l(26, 16, 22, 13), l(26, 16, 28, 11)]);
/// Regenerar solo las sucias.
pub const REGENERAR_SUCIAS: Ico = Ico::de(&[l(24, 9, 18, 5), l(18, 5, 11, 6), l(11, 6, 6, 11), l(6, 11, 6, 19), l(6, 19, 10, 25), l(10, 25, 17, 27)], &[l(18, 14, 28, 24), l(28, 14, 18, 24)]);
/// Recorrido con la herramienta encima: ver el recorrido (Backplot).
pub const BACKPLOT: Ico = Ico::de(&[l(4, 26, 12, 18), l(12, 18, 20, 22), l(20, 22, 28, 12)], &[l(20, 4, 20, 14), l(16, 4, 24, 4), d(20, 16, 2)]);
/// Bloque con un tilde: verificar con material.
pub const VERIFICAR: Ico = Ico::de(&[l(4, 12, 20, 12), l(20, 12, 20, 26), l(20, 26, 4, 26), l(4, 26, 4, 12), l(4, 12, 10, 6), l(10, 6, 26, 6), l(26, 6, 20, 12), l(26, 6, 26, 20), l(26, 20, 20, 26)], &[l(8, 19, 11, 22), l(11, 22, 17, 15)]);
/// «G1»: postprocesar.
pub const POST: Ico = Ico::de(&[l(16, 8, 6, 8), l(6, 8, 6, 24), l(6, 24, 16, 24), l(16, 24, 16, 17), l(16, 17, 11, 17)], &[l(22, 11, 25, 8), l(25, 8, 25, 24), l(21, 24, 29, 24)]);
/// Ojo: mostrar u ocultar las trayectorias.
pub const VER_TRAYECTORIAS: Ico = Ico::de(&[l(3, 16, 9, 10), l(9, 10, 16, 8), l(16, 8, 23, 10), l(23, 10, 29, 16), l(29, 16, 23, 22), l(23, 22, 16, 24), l(16, 24, 9, 22), l(9, 22, 3, 16)], &[d(16, 16, 4)]);
/// Flecha de inserción hacia arriba.
pub const FLECHA_ARRIBA: Ico = Ico::de(&[l(16, 27, 16, 9)], &[l(16, 5, 8, 14), l(16, 5, 24, 14), l(8, 14, 24, 14)]);
/// Flecha de inserción hacia abajo.
pub const FLECHA_ABAJO: Ico = Ico::de(&[l(16, 5, 16, 23)], &[l(16, 27, 8, 18), l(16, 27, 24, 18), l(8, 18, 24, 18)]);
/// Flecha de inserción después de lo elegido.
pub const FLECHA_AQUI: Ico = Ico::de(&[l(14, 7, 28, 7), l(14, 25, 28, 25), l(14, 16, 28, 16)], &[l(4, 10, 11, 16), l(11, 16, 4, 22), l(4, 22, 4, 10)]);
/// Subir la operación.
pub const SUBIR: Ico = Ico::de(&[l(6, 26, 26, 26), l(16, 22, 16, 8)], &[l(16, 5, 10, 11), l(16, 5, 22, 11)]);
/// Bajar la operación.
pub const BAJAR: Ico = Ico::de(&[l(6, 6, 26, 6), l(16, 10, 16, 24)], &[l(16, 27, 10, 21), l(16, 27, 22, 21)]);
/// Barras que se juntan: ordenar por herramienta.
pub const ORDENAR: Ico = Ico::de(&[l(4, 7, 14, 7), l(4, 13, 14, 13), l(4, 19, 20, 19), l(4, 25, 20, 25)], &[l(25, 5, 25, 25), l(25, 25, 21, 21), l(25, 25, 29, 21)]);
/// Carpeta: grupo de trayectorias.
pub const GRUPO: Ico = Ico::de(&[l(4, 9, 12, 9), l(12, 9, 15, 12), l(15, 12, 28, 12), l(28, 12, 28, 25), l(28, 25, 4, 25), l(4, 25, 4, 9)], &[l(4, 15, 28, 15)]);
/// Engranaje: propiedades.
pub const AJUSTES: Ico = Ico::de(&[o(16, 16, 8), l(16, 3, 16, 8), l(16, 24, 16, 29), l(3, 16, 8, 16), l(24, 16, 29, 16), l(7, 7, 10, 10), l(22, 22, 25, 25), l(7, 25, 10, 22), l(22, 10, 25, 7)], &[o(16, 16, 3)]);
/// Fresadora: máquina.
pub const MAQUINA: Ico = Ico::de(&[l(6, 4, 26, 4), l(26, 4, 26, 12), l(26, 12, 6, 12), l(6, 12, 6, 4), l(16, 12, 16, 18), l(4, 27, 28, 27), l(8, 24, 24, 24), l(8, 24, 8, 27), l(24, 24, 24, 27)], &[l(14, 18, 18, 18), l(14, 18, 16, 22), l(18, 18, 16, 22)]);
