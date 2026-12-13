//! fuente: **la fuente vectorial de trazos propia** (las letras), sin dibujo: la usan
//! la pantalla (RustGraph `texto` las dibuja), el grabado y el código W (la carga «glifo → forma»).
//! Separada de `texto` el 2026-12-06: las letras son de todos; dibujarlas es de RustGraph.
//!
//! Fuente vectorial de trazos (propia): letras de grosor uniforme con bordes
//! suavizados, a cualquier tamaño y con posicionamiento subpíxel.
//!
//! Cada glifo es un texto corto en un mini-lenguaje, sobre una caja de línea de
//! 32 unidades de alto (y crece hacia abajo):
//!
//! | métrica          | y    |
//! |------------------|------|
//! | ascendente       | 4    |
//! | alto de mayúscula| 5    |
//! | alto de x        | 12   |
//! | línea base       | 25   |
//! | descendente      | 31   |
//!
//! Comandos (números con un decimal como máximo):
//! - `M x y`            mover la pluma sin dibujar
//! - `L x y`            línea hasta (x, y)
//! - `A cx cy rx ry a0 a1` arco elíptico de `a0` a `a1` grados (0 = derecha,
//!   90 = abajo); si `a1 < a0` recorre en sentido contrario
//! - `D x y r`          punto relleno de radio `r`
//!
//! Sin alloc ni floats: cada glifo se interpreta a un búfer fijo de segmentos.
#![no_std]


/// Unidades de la caja de línea.
pub const CAJA: i64 = 32;
/// Subunidades por unidad (precisión del trazado).
pub const SUB: i64 = 16;
/// Capacidad fija de segmentos y puntos por glifo (registro fijo).
const MAX_SEG: usize = 160;
const MAX_PUNTOS: usize = 6;

/// Tamaño y peso del texto.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Fuente {
    /// Alto de la caja de línea en píxeles.
    pub alto: u32,
    /// Semigrosor del trazo en 1/16 de unidad (18 ≈ regular, 27 ≈ negrita).
    pub semi: u16,
    /// Espaciado extra entre letras, en 1/16 de unidad.
    pub espaciado: i16,
    /// Avance fijo por carácter (décimas de unidad, como los glifos); 0 =
    /// proporcional. Con avance fijo cada glifo se centra en su celda: el texto
    /// queda en columnas (código, G-code, tablas).
    pub mono: u16,
}

impl Fuente {
    pub const NORMAL: Fuente = Fuente { alto: 18, semi: 18, espaciado: 10, mono: 0 };
    pub const NEGRITA: Fuente = Fuente { alto: 18, semi: 27, espaciado: 16, mono: 0 };
    pub const PEQUENA: Fuente = Fuente { alto: 15, semi: 20, espaciado: 14, mono: 0 };
    pub const TITULO: Fuente = Fuente { alto: 26, semi: 24, espaciado: 8, mono: 0 };
    /// Monoespaciada para código y G-code.
    pub const MONO: Fuente = Fuente { alto: 17, semi: 18, espaciado: 0, mono: 170 };

    pub const fn con_alto(mut self, alto: u32) -> Self { self.alto = alto; self }
    pub const fn negrita(mut self) -> Self { self.semi = self.semi * 3 / 2; self.espaciado += 8; self }
    pub const fn monoespaciada(mut self, avance: u16) -> Self { self.mono = avance; self }
}

// ──────────────────────────────────────────────────────────────────────────────
// Tabla de glifos
// ──────────────────────────────────────────────────────────────────────────────

/// Marca diacrítica que se dibuja sobre la letra base.
#[derive(Copy, Clone)]
enum Marca { Aguda, Grave, Tilde, Dieresis, Circunfleja }

const fn trazo_marca(m: Marca) -> &'static str {
    match m {
        Marca::Aguda => "M -1.3 3.2 L 1.6 0",
        Marca::Grave => "M -1.6 0 L 1.3 3.2",
        Marca::Tilde => "A -1.5 2 1.5 1.3 180 360 A 1.5 2 1.5 1.3 180 0",
        Marca::Dieresis => "D -2.2 1.6 1.25 D 2.2 1.6 1.25",
        Marca::Circunfleja => "M -2.6 3.2 L 0 0 L 2.6 3.2",
    }
}

/// Glifo base: (avance en unidades ×10, trazos).
pub type Base = (u16, &'static str);

// Trazos compartidos por las letras con acento.
const A_MIN: Base = (140, "A 6.5 18.5 5 6.5 0 360 M 11.5 12 L 11.5 25");
const E_MIN: Base = (130, "M 1.5 18.5 L 11.5 18.5 A 6.5 18.5 5 6.5 0 -320");
const I_SIN_PUNTO: Base = (50, "M 2 12 L 2 25");
const O_MIN: Base = (130, "A 6.5 18.5 5 6.5 0 360");
const U_MIN: Base = (130, "M 1.5 12 L 1.5 20 A 6 20 4.5 5 180 0 M 10.5 12 L 10.5 25");
const N_MIN: Base = (130, "M 1.5 12 L 1.5 25 M 1.5 17 A 6 17 4.5 5 180 360 L 10.5 25");
const C_MIN: Base = (120, "A 6.5 18.5 5 6.5 40 320");
const A_MAY: Base = (140, "M 1 25 L 7 5 L 13 25 M 3.2 18 L 10.8 18");
const E_MAY: Base = (130, "M 11 5 L 2 5 L 2 25 L 11 25 M 2 15 L 9.5 15");
const I_MAY: Base = (45, "M 2 5 L 2 25");
const O_MAY: Base = (170, "A 8.5 15 7 10 0 360");
const U_MAY: Base = (150, "M 2 5 L 2 19 A 7.5 19 5.5 6 180 0 L 13 5");
const N_MAY: Base = (150, "M 2 25 L 2 5 L 13 25 L 13 5");
const C_MAY: Base = (150, "A 8 15 6.5 10 40 320");
const S_FORMA: &str = "A 7 10 5 5 330 90 A 7 20 5.5 5 270 510";
const PREGUNTA: &str = "A 6 9.5 4.5 4.5 200 450 L 6 18 D 6 24 1.3";

/// Glifo completo: base + marca opcional (con su posición) + extra opcional.
pub struct Glifo {
    pub base: Base,
    marca: Option<Marca>,
    /// Trazo extra (cedilla, barra de Ø).
    pub extra: &'static str,
    /// `true` si la marca va sobre una mayúscula.
    pub mayus: bool,
}

const fn g(base: Base) -> Glifo { Glifo { base, marca: None, extra: "", mayus: false } }
const fn gm(base: Base, m: Marca) -> Glifo { Glifo { base, marca: Some(m), extra: "", mayus: false } }
const fn gmy(base: Base, m: Marca) -> Glifo { Glifo { base, marca: Some(m), extra: "", mayus: true } }
const fn gx(base: Base, extra: &'static str) -> Glifo { Glifo { base, marca: None, extra, mayus: false } }

/// Recuadro para caracteres sin glifo.
const DESCONOCIDO: Base = (100, "M 1.5 5 L 8.5 5 L 8.5 25 L 1.5 25 L 1.5 5");

pub fn glifo(c: char) -> Glifo {
    match c {
        ' ' => g((50, "")),
        // ── minúsculas ──
        'a' => g(A_MIN),
        'b' => g((130, "M 1.5 4 L 1.5 25 A 6.5 18.5 5 6.5 0 360")),
        'c' => g(C_MIN),
        'd' => g((130, "A 6.5 18.5 5 6.5 0 360 M 11.5 4 L 11.5 25")),
        'e' => g(E_MIN),
        'f' => g((85, "M 3.5 25 L 3.5 8 A 7 8 3.5 4 180 300 M 0.5 12 L 7.5 12")),
        'g' => g((140, "A 6.5 18.5 5 6.5 0 360 M 11.5 12 L 11.5 26 A 6.5 26 5 4.5 0 150")),
        'h' => g((130, "M 1.5 4 L 1.5 25 M 1.5 17 A 6 17 4.5 5 180 360 L 10.5 25")),
        'i' => g((50, "M 2 12 L 2 25 D 2 7.3 1.3")),
        'j' => g((65, "M 3.5 12 L 3.5 28 A 1 28 2.5 3 0 120 D 3.5 7.3 1.3")),
        'k' => g((115, "M 1.5 4 L 1.5 25 M 10 12 L 1.5 20 M 4.5 17.5 L 10.5 25")),
        'l' => g((50, "M 2 4 L 2 25")),
        'm' => g((185, "M 1.5 12 L 1.5 25 M 1.5 16.5 A 5 16.5 3.5 4.5 180 360 L 8.5 25 M 8.5 16.5 A 12 16.5 3.5 4.5 180 360 L 15.5 25")),
        'n' => g(N_MIN),
        'o' => g(O_MIN),
        'p' => g((130, "M 1.5 12 L 1.5 31 A 6.5 18.5 5 6.5 0 360")),
        'q' => g((130, "A 6.5 18.5 5 6.5 0 360 M 11.5 12 L 11.5 31")),
        'r' => g((85, "M 1.5 12 L 1.5 25 M 1.5 18 A 6.5 18 5 6 180 290")),
        's' => g((115, "A 6 15.25 4.25 3.25 330 90 A 6 21.75 4.5 3.25 270 510")),
        't' => g((85, "M 3.5 7 L 3.5 22 A 6.5 22 3 3 180 90 M 0.5 12 L 7.5 12")),
        'u' => g(U_MIN),
        'v' => g((120, "M 1 12 L 6 25 L 11 12")),
        'w' => g((170, "M 1 12 L 4.5 25 L 8.5 14 L 12.5 25 L 16 12")),
        'x' => g((120, "M 1.5 12 L 10.5 25 M 10.5 12 L 1.5 25")),
        'y' => g((120, "M 1 12 L 6.2 25 M 11 12 L 4.5 31")),
        'z' => g((120, "M 1.5 12 L 10.5 12 L 1.5 25 L 10.5 25")),
        // ── mayúsculas ──
        'A' => g(A_MAY),
        'B' => g((140, "M 2 25 L 2 5 L 7.5 5 A 7.5 9.75 4.25 4.75 270 450 L 2 14.5 M 7.5 14.5 A 7.5 19.75 5 5.25 270 450 L 2 25")),
        'C' => g(C_MAY),
        'D' => g((155, "M 2 5 L 2 25 L 6 25 A 6 15 7 10 90 -90 L 2 5")),
        'E' => g(E_MAY),
        'F' => g((120, "M 11 5 L 2 5 L 2 25 M 2 15 L 9.5 15")),
        'G' => g((160, "A 8 15 6.5 10 -40 -360 M 14.5 15 L 9 15")),
        'H' => g((150, "M 2 5 L 2 25 M 13 5 L 13 25 M 2 15 L 13 15")),
        'I' => g(I_MAY),
        'J' => g((115, "M 9 5 L 9 20 A 5 20 4 5 0 160")),
        'K' => g((140, "M 2 5 L 2 25 M 12.5 5 L 2 17 M 5.5 13.5 L 13 25")),
        'L' => g((120, "M 2 5 L 2 25 L 11 25")),
        'M' => g((180, "M 2 25 L 2 5 L 9 20 L 16 5 L 16 25")),
        'N' => g(N_MAY),
        'O' => g(O_MAY),
        'P' => g((135, "M 2 25 L 2 5 L 7.5 5 A 7.5 10.25 5 5.25 270 450 L 2 15.5")),
        'Q' => g((170, "A 8.5 15 7 10 0 360 M 10.5 20 L 15.5 26.5")),
        'R' => g((140, "M 2 25 L 2 5 L 7.5 5 A 7.5 10.25 5 5.25 270 450 L 2 15.5 M 7.5 15.5 L 13 25")),
        'S' => g((140, S_FORMA)),
        'T' => g((140, "M 1 5 L 13 5 M 7 5 L 7 25")),
        'U' => g(U_MAY),
        'V' => g((140, "M 1 5 L 7 25 L 13 5")),
        'W' => g((190, "M 1 5 L 5 25 L 9.5 9 L 14 25 L 18 5")),
        'X' => g((140, "M 1.5 5 L 12.5 25 M 12.5 5 L 1.5 25")),
        'Y' => g((140, "M 1 5 L 7 15 L 13 5 M 7 15 L 7 25")),
        'Z' => g((140, "M 2 5 L 12 5 L 2 25 L 12 25")),
        // ── dígitos (ancho fijo: las cotas quedan alineadas) ──
        '0' => g((120, "A 6 15 4.5 10 0 360")),
        '1' => g((120, "M 3 8 L 6.5 5 L 6.5 25")),
        '2' => g((120, "A 6 9.5 4.5 4.5 200 400 L 1.5 25 L 10.5 25")),
        '3' => g((120, "A 6 9.75 4.25 4.75 200 450 A 6 19.75 4.75 5.25 270 520")),
        '4' => g((120, "M 8.5 25 L 8.5 5 L 1 19 L 11.5 19")),
        '5' => g((120, "M 10 5 L 2.5 5 L 2.5 14 A 6 19 4.5 6 225 520")),
        '6' => g((120, "A 6 19 4.5 6 0 360 M 1.5 19 L 1.5 12 A 6.5 12 5 7 180 300")),
        '7' => g((120, "M 1.5 5 L 10.5 5 L 4.5 25")),
        '8' => g((120, "A 6 9.75 4 4.75 0 360 A 6 19.75 4.75 5.25 0 360")),
        '9' => g((120, "A 6 11 4.5 6 0 360 M 10.5 11 L 10.5 18 A 5.5 18 5 7 0 120")),
        // ── puntuación y símbolos ──
        '.' => g((45, "D 2 24 1.3")),
        ',' => g((45, "M 2.2 23.5 L 1.2 27.5")),
        ':' => g((45, "D 2 13 1.3 D 2 24 1.3")),
        ';' => g((45, "D 2.2 13 1.3 M 2.2 23.5 L 1.2 27.5")),
        '!' => g((45, "M 2 5 L 2 19.5 D 2 24 1.3")),
        '?' => g((115, PREGUNTA)),
        '\'' => g((40, "M 2 5 L 2 9")),
        '"' => g((70, "M 2 5 L 2 9 M 5 5 L 5 9")),
        '`' => g((60, "M 2 5 L 4 8")),
        '-' => g((90, "M 1.5 18 L 7.5 18")),
        '_' => g((110, "M 0 28 L 11 28")),
        '+' => g((120, "M 6 12 L 6 22 M 1 17 L 11 17")),
        '=' => g((120, "M 1.5 14.5 L 10.5 14.5 M 1.5 20 L 10.5 20")),
        '*' => g((120, "M 6 7 L 6 15 M 2.5 9 L 9.5 13 M 9.5 9 L 2.5 13")),
        '/' => g((100, "M 9 4 L 1 27")),
        '\\' => g((100, "M 1 4 L 9 27")),
        '(' => g((70, "A 8 15.5 5.5 12.5 120 240")),
        ')' => g((70, "A -1 15.5 5.5 12.5 -60 60")),
        '[' => g((70, "M 6 3 L 2.5 3 L 2.5 28 L 6 28")),
        ']' => g((70, "M 1 3 L 4.5 3 L 4.5 28 L 1 28")),
        '{' => g((80, "M 7 3 A 7 6 2.5 3 270 180 L 4.5 12 L 2 15.5 L 4.5 19 L 4.5 25 A 7 25 2.5 3 180 90")),
        '}' => g((80, "M 1 3 A 1 6 2.5 3 270 360 L 3.5 12 L 6 15.5 L 3.5 19 L 3.5 25 A 1 25 2.5 3 0 90")),
        '<' => g((120, "M 10 12 L 2 17.5 L 10 23")),
        '>' => g((120, "M 2 12 L 10 17.5 L 2 23")),
        '|' => g((45, "M 2 3 L 2 29")),
        '#' => g((130, "M 4.5 6 L 3 24 M 9.5 6 L 8 24 M 1.5 11.5 L 11.5 11.5 M 1 18.5 L 11 18.5")),
        '%' => g((150, "A 3.5 9 2.5 3.5 0 360 A 11.5 21 2.5 3.5 0 360 M 12 5 L 3 25")),
        '&' => g((145, "M 13 25 L 4.6 12.8 A 6.8 9.3 2.6 4 147 393 L 3 18 A 6.5 21 4 4.2 210 450 L 12.5 17")),
        '@' => g((180, "A 9 16 3 3.8 0 360 M 12 12.5 L 12 18 A 14 18 2 2 180 90 A 9 16 7.5 9 20 340")),
        '$' => g((140, "A 7 10 5 5 330 90 A 7 20 5.5 5 270 510 M 7 3 L 7 27")),
        '^' => g((120, "M 2 11 L 6 5 L 10 11")),
        '~' => g((120, "A 4 18 2.5 2 180 360 A 9 18 2.5 2 180 0")),
        // ── español ──
        'á' => gm(A_MIN, Marca::Aguda), 'é' => gm(E_MIN, Marca::Aguda), 'í' => gm(I_SIN_PUNTO, Marca::Aguda),
        'ó' => gm(O_MIN, Marca::Aguda), 'ú' => gm(U_MIN, Marca::Aguda),
        'à' => gm(A_MIN, Marca::Grave), 'è' => gm(E_MIN, Marca::Grave), 'ò' => gm(O_MIN, Marca::Grave),
        'â' => gm(A_MIN, Marca::Circunfleja), 'ê' => gm(E_MIN, Marca::Circunfleja), 'ô' => gm(O_MIN, Marca::Circunfleja),
        'ü' => gm(U_MIN, Marca::Dieresis), 'ï' => gm(I_SIN_PUNTO, Marca::Dieresis),
        'ñ' => gm(N_MIN, Marca::Tilde), 'ã' => gm(A_MIN, Marca::Tilde), 'õ' => gm(O_MIN, Marca::Tilde),
        'Á' => gmy(A_MAY, Marca::Aguda), 'É' => gmy(E_MAY, Marca::Aguda), 'Í' => gmy(I_MAY, Marca::Aguda),
        'Ó' => gmy(O_MAY, Marca::Aguda), 'Ú' => gmy(U_MAY, Marca::Aguda), 'Ü' => gmy(U_MAY, Marca::Dieresis),
        'Ñ' => gmy(N_MAY, Marca::Tilde),
        'ç' => gx(C_MIN, "M 6.5 25 L 5.5 28.5"), 'Ç' => gx(C_MAY, "M 8 25 L 7 28.5"),
        '¿' => g((115, "D 6 12 1.3 M 6 16 L 6 20 A 6 24.5 4.5 4.5 270 20")),
        '«' => g((130, "M 6 13 L 2 17.5 L 6 22 M 11 13 L 7 17.5 L 11 22")),
        '»' => g((130, "M 2 13 L 6 17.5 L 2 22 M 7 13 L 11 17.5 L 7 22")),
        '´' => g((70, "M 2.5 9 L 5.5 4")),
        '¨' => g((90, "D 2.5 7 1.3 D 6.5 7 1.3")),
        '“' => g((90, "M 3.5 5 L 2 9 M 7 5 L 5.5 9")),
        '”' => g((90, "M 3.5 5 L 2 9 M 7 5 L 5.5 9")),
        '‘' => g((50, "M 3 5 L 1.5 9")),
        '’' => g((50, "M 3 5 L 1.5 9")),
        '–' => g((120, "M 1 18 L 11 18")),
        '—' => g((200, "M 1 18 L 19 18")),
        '¡' => g((45, "D 2 13 1.3 M 2 17.5 L 2 31")),
        // ── técnicos (CAD / CNC) ──
        '°' => g((80, "A 4 8 2.5 2.5 0 360")),
        'º' => g((80, "A 4 9 2.5 3 0 360 M 1.5 14.5 L 6.5 14.5")),
        'ª' => g((80, "A 4 9 2.5 3 0 360 M 6.5 6 L 6.5 12 M 1.5 14.5 L 6.5 14.5")),
        '±' => g((120, "M 6 11 L 6 19 M 1 15 L 11 15 M 1 23.5 L 11 23.5")),
        '≤' => g((120, "M 10 10 L 2 14.5 L 10 19 M 2 23 L 10 23")),
        '≥' => g((120, "M 2 10 L 10 14.5 L 2 19 M 2 23 L 10 23")),
        '≈' => g((120, "A 4 15 2.5 2 180 360 A 9 15 2.5 2 180 0 A 4 21 2.5 2 180 360 A 9 21 2.5 2 180 0")),
        '·' => g((50, "D 2.5 17 1.3")),
        '…' => g((120, "D 2 24 1.3 D 6 24 1.3 D 10 24 1.3")),
        '→' => g((140, "M 1.5 18 L 12.5 18 M 8.5 14 L 12.5 18 L 8.5 22")),
        '•' => g((70, "D 3.5 17 2.4")),
        '×' => g((120, "M 2 13 L 10 21 M 10 13 L 2 21")),
        '÷' => g((120, "M 1 17 L 11 17 D 6 12.5 1.3 D 6 21.5 1.3")),
        'µ' => g((130, "M 1.5 12 L 1.5 31 M 1.5 20 A 6 20 4.5 5 180 0 M 10.5 12 L 10.5 25")),
        'Ø' => gx(O_MAY, "M 15 4 L 2 26"),
        'ø' | '⌀' => gx(O_MIN, "M 12 11 L 1 26"),
        '€' => g((150, "A 9 15 6 10 40 320 M 0.5 13 L 9 13 M 0.5 17.5 L 9 17.5")),
        '²' => g((80, "A 4 6.5 2.5 2.5 200 400 L 1.5 13 L 6.5 13")),
        '³' => g((80, "A 4 6.2 2.3 2.2 200 450 A 4 10.7 2.6 2.3 270 520")),
        _ => g(DESCONOCIDO),
    }
}

// ──────────────────────────────────────────────────────────────────────────────
// Intérprete del mini-lenguaje → búfer fijo de segmentos
// ──────────────────────────────────────────────────────────────────────────────

/// Seno ×16384 para 0..=90 grados.
const SENO: [i32; 91] = [
    0, 286, 572, 857, 1143, 1428, 1713, 1997, 2280, 2563, 2845, 3126, 3406, 3686, 3964, 4240, 4516,
    4790, 5063, 5334, 5604, 5872, 6138, 6402, 6664, 6924, 7182, 7438, 7692, 7943, 8192, 8438, 8682,
    8923, 9162, 9397, 9630, 9860, 10087, 10311, 10531, 10749, 10963, 11174, 11381, 11585, 11786, 11982,
    12176, 12365, 12551, 12733, 12911, 13085, 13255, 13421, 13583, 13741, 13894, 14044, 14189, 14330,
    14466, 14598, 14726, 14849, 14968, 15082, 15191, 15296, 15396, 15491, 15582, 15668, 15749, 15826,
    15897, 15964, 16026, 16083, 16135, 16182, 16225, 16262, 16294, 16322, 16344, 16362, 16374, 16382,
    16384,
];

/// Seno ×16384 de un ángulo entero en grados (cualquier signo).
fn seno(grados: i32) -> i32 {
    let a = grados.rem_euclid(360);
    match a {
        0..=90 => SENO[a as usize],
        91..=180 => SENO[(180 - a) as usize],
        181..=270 => -SENO[(a - 180) as usize],
        _ => -SENO[(360 - a) as usize],
    }
}
fn coseno(grados: i32) -> i32 { seno(grados + 90) }

/// Trazos de un glifo ya interpretados, en subunidades (1/16 de unidad).
pub struct Trazado {
    pub seg: [(i32, i32, i32, i32); MAX_SEG],
    pub n_seg: usize,
    pub puntos: [(i32, i32, i32); MAX_PUNTOS],
    pub n_puntos: usize,
    /// Caja envolvente (x0, y0, x1, y1) en subunidades.
    pub caja: (i32, i32, i32, i32),
}

impl Trazado {
    pub const fn vacio() -> Self {
        Self { seg: [(0, 0, 0, 0); MAX_SEG], n_seg: 0, puntos: [(0, 0, 0); MAX_PUNTOS], n_puntos: 0,
               caja: (i32::MAX, i32::MAX, i32::MIN, i32::MIN) }
    }

    fn incluir(&mut self, x: i32, y: i32, r: i32) {
        self.caja.0 = self.caja.0.min(x - r);
        self.caja.1 = self.caja.1.min(y - r);
        self.caja.2 = self.caja.2.max(x + r);
        self.caja.3 = self.caja.3.max(y + r);
    }

    fn linea(&mut self, a: (i32, i32), b: (i32, i32)) {
        if self.n_seg < MAX_SEG {
            self.seg[self.n_seg] = (a.0, a.1, b.0, b.1);
            self.n_seg += 1;
            self.incluir(a.0, a.1, 0);
            self.incluir(b.0, b.1, 0);
        }
    }

    /// Interpreta `src` desplazado (dx, dy) subunidades y lo agrega.
    fn agregar(&mut self, src: &str, dx: i32, dy: i32) {
        let mut tok = Tokens { b: src.as_bytes(), i: 0 };
        let mut pluma = (dx, dy);
        while let Some(cmd) = tok.comando() {
            match cmd {
                b'M' => { let (x, y) = (tok.num(), tok.num()); pluma = (x + dx, y + dy); }
                b'L' => {
                    let p = (tok.num() + dx, tok.num() + dy);
                    self.linea(pluma, p);
                    pluma = p;
                }
                b'A' => {
                    let (cx, cy) = (tok.num() + dx, tok.num() + dy);
                    let (rx, ry) = (tok.num(), tok.num());
                    let a0 = (tok.num() + 8) >> 4;
                    let a1 = (tok.num() + 8) >> 4;
                    let barrido = (a1 - a0).abs();
                    let pasos = ((barrido + 11) / 12).max(1);
                    let punto = |a: i32| (cx + (rx as i64 * coseno(a) as i64 / 16384) as i32,
                                          cy + (ry as i64 * seno(a) as i64 / 16384) as i32);
                    let mut prev = punto(a0);
                    for k in 1..=pasos {
                        let p = punto(a0 + (a1 - a0) * k / pasos);
                        self.linea(prev, p);
                        prev = p;
                    }
                    pluma = prev;
                }
                b'D' => {
                    let (x, y, r) = (tok.num() + dx, tok.num() + dy, tok.num());
                    if self.n_puntos < MAX_PUNTOS {
                        self.puntos[self.n_puntos] = (x, y, r);
                        self.n_puntos += 1;
                        self.incluir(x, y, r);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Lector de comandos y números ("12", "-3.5") del mini-lenguaje.
struct Tokens<'a> { b: &'a [u8], i: usize }

impl Tokens<'_> {
    fn saltar(&mut self) {
        while self.i < self.b.len() && (self.b[self.i] == b' ' || self.b[self.i] == b',') { self.i += 1; }
    }
    fn comando(&mut self) -> Option<u8> {
        self.saltar();
        let c = *self.b.get(self.i)?;
        self.i += 1;
        Some(c)
    }
    /// Número decimal → subunidades (×16).
    fn num(&mut self) -> i32 {
        self.saltar();
        let mut neg = false;
        if self.b.get(self.i) == Some(&b'-') { neg = true; self.i += 1; }
        let mut ent: i32 = 0;
        while let Some(&d) = self.b.get(self.i) {
            if d.is_ascii_digit() { ent = ent * 10 + (d - b'0') as i32; self.i += 1; } else { break; }
        }
        let mut frac: i32 = 0;
        let mut div: i32 = 1;
        if self.b.get(self.i) == Some(&b'.') {
            self.i += 1;
            while let Some(&d) = self.b.get(self.i) {
                if d.is_ascii_digit() { if div < 1000 { frac = frac * 10 + (d - b'0') as i32; div *= 10; } self.i += 1; } else { break; }
            }
        }
        let v = ent * SUB as i32 + (frac * SUB as i32 + div / 2) / div;
        if neg { -v } else { v }
    }
}

/// Interpreta un glifo completo (base + marca + extra).
pub fn trazar(gl: &Glifo, t: &mut Trazado) {
    *t = Trazado::vacio();
    t.agregar(gl.base.1, 0, 0);
    if !gl.extra.is_empty() { t.agregar(gl.extra, 0, 0); }
    if let Some(m) = gl.marca {
        // Centro horizontal del glifo base y altura según caja.
        let cx = if t.n_seg + t.n_puntos > 0 { (t.caja.0 + t.caja.2) / 2 } else { 0 };
        let y = if gl.mayus { 0 } else { 6 * SUB as i32 };
        t.agregar(trazo_marca(m), cx, y);
    }
}

/// Trazos de un carácter para mecanizar (grabado), con la misma forma que se
/// dibuja en pantalla: `segmento(x0, y0, x1, y1)` por cada tramo (los arcos ya
/// vienen en tramos de 12° como mucho) y `punto(x, y, r)` por cada punto. Todo
/// en 1/16 de unidad sobre la caja de 32 unidades, con la y hacia abajo y la
/// línea base en y = 25·16. Devuelve el avance del carácter (1/16 de unidad).
pub fn trazos_caracter(c: char, mut segmento: impl FnMut(i32, i32, i32, i32), mut punto: impl FnMut(i32, i32, i32)) -> i32 {
    let gl = glifo(c);
    let mut t = Trazado::vacio();
    trazar(&gl, &mut t);
    for &(x0, y0, x1, y1) in &t.seg[..t.n_seg] {
        segmento(x0, y0, x1, y1);
    }
    for &(x, y, r) in &t.puntos[..t.n_puntos] {
        punto(x, y, r);
    }
    gl.base.0 as i32 * SUB as i32 / 10
}

// ──────────────────────────────────────────────────────────────────────────────
// Medición y dibujo
// ──────────────────────────────────────────────────────────────────────────────

/// Avance de un carácter en subunidades.
/// Los comandos de un carácter **tal cual están escritos** (sin pasar los arcos a rectas), para
/// las cargas que los quieren exactos (la carga «glifo → forma»): `comando(letra, v)` con
/// `b'M'` (x, y), `b'L'` (x, y), `b'A'` (cx, cy, rx, ry, a0, a1) y `b'D'` (x, y, r). Todo en
/// 1/16 de unidad sobre la caja de 32 unidades, con la y hacia abajo (los ángulos en 1/16 de
/// grado, 0 = derecha, 90 = abajo) y el acento ya corrido a su lugar. Devuelve el avance, como
/// [`trazos_caracter`].
pub fn comandos_caracter(c: char, mut comando: impl FnMut(u8, [i32; 6])) -> i32 {
    let gl = glifo(c);
    let mut emitir = |src: &str, dx: i32, dy: i32| {
        let mut tok = Tokens { b: src.as_bytes(), i: 0 };
        while let Some(cmd) = tok.comando() {
            let v = match cmd {
                b'M' | b'L' => [tok.num() + dx, tok.num() + dy, 0, 0, 0, 0],
                b'A' => {
                    let (cx, cy) = (tok.num() + dx, tok.num() + dy);
                    let (rx, ry, a0, a1) = (tok.num(), tok.num(), tok.num(), tok.num());
                    [cx, cy, rx, ry, a0, a1]
                }
                b'D' => [tok.num() + dx, tok.num() + dy, tok.num(), 0, 0, 0],
                _ => continue,
            };
            comando(cmd, v);
        }
    };
    emitir(gl.base.1, 0, 0);
    if !gl.extra.is_empty() { emitir(gl.extra, 0, 0); }
    if let Some(m) = gl.marca {
        // El acento va donde lo pone `trazar`: centrado sobre la caja de la letra base.
        let mut t = Trazado::vacio();
        t.agregar(gl.base.1, 0, 0);
        if !gl.extra.is_empty() { t.agregar(gl.extra, 0, 0); }
        let cx = if t.n_seg + t.n_puntos > 0 { (t.caja.0 + t.caja.2) / 2 } else { 0 };
        let y = if gl.mayus { 0 } else { 6 * SUB as i32 };
        emitir(trazo_marca(m), cx, y);
    }
    gl.base.0 as i32 * SUB as i32 / 10
}

pub fn avance(c: char, f: &Fuente) -> i64 {
    let base = if f.mono > 0 { f.mono as i64 } else { glifo(c).base.0 as i64 };
    base * SUB / 10 + f.espaciado as i64
}

/// Posición x (píxeles, redondeada) del inicio de la columna `col` en una fuente
/// monoespaciada, sin acumular error de redondeo. 0 si es proporcional.
pub fn x_columna(f: &Fuente, col: u32) -> i32 {
    if f.mono == 0 {
        return 0;
    }
    let sub = (f.mono as i64 * SUB / 10 + f.espaciado as i64) * col as i64;
    ((sub * f.alto as i64 + CAJA * SUB / 2) / (CAJA * SUB)) as i32
}

/// Ancho de una celda de la fuente monoespaciada, en píxeles (redondeado). 0
/// si la fuente es proporcional.
pub fn ancho_celda(f: &Fuente) -> u32 {
    if f.mono == 0 {
        return 0;
    }
    let sub = f.mono as i64 * SUB / 10 + f.espaciado as i64;
    ((sub * f.alto as i64 + CAJA * SUB / 2) / (CAJA * SUB)) as u32
}

/// Ancho en píxeles de `texto` con la fuente `f`.
pub fn ancho(texto: &str, f: &Fuente) -> u32 {
    let sub: i64 = texto.chars().map(|c| avance(c, f)).sum();
    ((sub * f.alto as i64 + CAJA * SUB / 2) / (CAJA * SUB)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todos_los_glifos_entran_en_el_bufer() {
        let mut t = Trazado::vacio();
        for c in (32u8..127).map(|b| b as char).chain("áéíóúñÑÁÉÍÓÚüÜçÇ¿¡°º±·×÷µØø€²³".chars()) {
            trazar(&glifo(c), &mut t);
            assert!(t.n_seg < MAX_SEG, "{c:?} llena el búfer");
            if c != ' ' { assert!(t.n_seg + t.n_puntos > 0, "{c:?} vacío"); }
        }
    }

    #[test]
    fn digitos_de_ancho_fijo() {
        let f = Fuente::NORMAL;
        let w = ancho("0", &f);
        for d in "123456789".chars() {
            let mut b = [0u8; 4];
            assert_eq!(ancho(d.encode_utf8(&mut b), &f), w);
        }
    }
}

#[cfg(test)]
mod pruebas_mono {
    use super::*;

    #[test]
    fn monoespaciada_alinea_columnas() {
        let f = Fuente::MONO;
        let w = ancho("MMMM", &f);
        assert_eq!(ancho("....", &f), w);
        assert_eq!(ancho("G1X0", &f), w);
        let celda = ancho_celda(&f);
        assert!(celda > 0);
        assert!((w as i64 - 4 * celda as i64).abs() <= 1);
        assert_eq!(ancho_celda(&Fuente::NORMAL), 0);
        assert_eq!(x_columna(&f, 4), w as i32);
        assert_eq!(x_columna(&f, 0), 0);
        assert!(ancho("....", &Fuente::NORMAL) < ancho("MMMM", &Fuente::NORMAL));
    }
}

