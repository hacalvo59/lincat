use motor::q64::Q64;

/// Evento de registro fijo: cabecera de 32 bits + byte de control + dato de 128 bits.
/// Siempre el mismo tamaño (idea de los registros de COBOL): un único formato para todo.
///
/// En el bus viaja dentro de `Evento::Registro { cab, control, dato }`, en la misma
/// casilla de 32 bytes que cualquier otro evento: un Q64.64 entero cabe en UN
/// paquete y en UN ciclo, sin memoria extra (desde el 2026-12-12).
///
/// Cabecera (`cab`):
///
/// ```text
///   bit  31     CTRL       1 = válido, 0 = nulo
///   bits 30-29  TIPO       00 pedido · 01 respuesta · 10 sistema · 11 dato
///   bits 28-22  ENTIDAD    7 bits (0..127): el objeto o el tensor
///   bits 21-19  MATRIZ     3 bits (0..7): la matriz (la posición en el tensor)
///   bits 18-14  CASILLA    5 bits (0..31): la casilla de la matriz de 8 × 4
///   bits 13-11  FORMATO    qué es el dato: entero, Q64, bits de capas…
///   bits 10-8   JERARQUIA  0 = la más urgente (para el planificador del bus)
///   bits  7-0   FLAGS      8 bits = 7 + 1 (p. ej. los de cómputo de `logica`)
/// ```
///
/// Desde el 2026-11-30 (el tensor de 7 matrices de 8 × 4): MATRIZ + CASILLA nombran una
/// casilla exacta; antes MATRIZ tenía 7 bits y FLAGS 9. El id de cada matriz (su
/// comportamiento) vive en el tensor, no en la cabecera.
///
/// `control`: 7 señales + 1 (como el byte de activación de los widgets): los bits 0-6
/// son señales libres de quien publica (p. ej. qué matrices toca el paquete) y el bit 7
/// (`CONTROL_SIGUE`) dice que viene otro paquete de la misma tanda.
///
/// `dato`: 128 bits (un Q64.64 en crudo, un entero, una máscara…).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct Evento {
    pub cab: u32,
    pub control: u8,
    pub dato: u128,
}

/// Bit 7 del byte de control: el paquete sigue en otro (una tanda).
pub const CONTROL_SIGUE: u8 = 1 << 7;
/// Bits 0-6 del byte de control: las 7 señales.
pub const CONTROL_SENALES: u8 = 0x7F;

pub const CTRL_BIT: u32 = 1 << 31;
pub const TIPO_SHIFT: u32 = 29;
pub const TIPO_MASK: u32 = 0x3;
pub const ENTIDAD_SHIFT: u32 = 22;
pub const ENTIDAD_MASK: u32 = 0x7F;
pub const MATRIZ_SHIFT: u32 = 19;
pub const MATRIZ_MASK: u32 = 0x7;
pub const CASILLA_SHIFT: u32 = 14;
pub const CASILLA_MASK: u32 = 0x1F;
pub const FORMATO_SHIFT: u32 = 11;
pub const FORMATO_MASK: u32 = 0x7;
pub const JERARQUIA_SHIFT: u32 = 8;
pub const JERARQUIA_MASK: u32 = 0x7;
pub const FLAGS_MASK: u32 = 0xFF;

pub const TIPO_REQUEST: u8 = 0;
pub const TIPO_RESPONSE: u8 = 1;
pub const TIPO_SISTEMA: u8 = 2;
pub const TIPO_DATO: u8 = 3;

/// Formato del dato.
pub const FORMATO_ENTERO: u8 = 0;
/// Un Q64.64 en crudo (todo número de LINCAT es Q64).
pub const FORMATO_Q64: u8 = 1;
/// Una máscara de bits (p. ej. qué capas cambiaron).
pub const FORMATO_BITS: u8 = 2;

/// Jerarquía de lo que no dice otra cosa (la más urgente es la 0).
pub const JERARQUIA_COMUN: u8 = 3;

const fn cabecera(tipo: u8, entidad: u8, matriz: u8, formato: u8, flags: u32) -> u32 {
    cabecera_casilla(tipo, entidad, matriz, 0, formato, flags)
}

const fn cabecera_casilla(tipo: u8, entidad: u8, matriz: u8, casilla: u8, formato: u8, flags: u32) -> u32 {
    CTRL_BIT
        | ((tipo as u32) & TIPO_MASK) << TIPO_SHIFT
        | ((entidad as u32) & ENTIDAD_MASK) << ENTIDAD_SHIFT
        | ((matriz as u32) & MATRIZ_MASK) << MATRIZ_SHIFT
        | ((casilla as u32) & CASILLA_MASK) << CASILLA_SHIFT
        | ((formato as u32) & FORMATO_MASK) << FORMATO_SHIFT
        | (JERARQUIA_COMUN as u32) << JERARQUIA_SHIFT
        | (flags & FLAGS_MASK)
}

impl Evento {
    /// Evento vacío / nulo.
    pub const fn nulo() -> Self {
        Self { cab: 0, control: 0, dato: 0 }
    }

    /// Indica si el evento tiene el bit de control activado (es válido).
    pub const fn es_valido(&self) -> bool {
        self.cab & CTRL_BIT != 0
    }

    /// 0 = pedido, 1 = respuesta, 2 = sistema, 3 = dato.
    pub const fn tipo(&self) -> u8 {
        ((self.cab >> TIPO_SHIFT) & TIPO_MASK) as u8
    }

    pub const fn es_request(&self) -> bool {
        self.es_valido() && self.tipo() == TIPO_REQUEST
    }

    pub const fn es_response(&self) -> bool {
        self.es_valido() && self.tipo() == TIPO_RESPONSE
    }

    pub const fn es_dato(&self) -> bool {
        self.es_valido() && self.tipo() == TIPO_DATO
    }

    /// La entidad a la que va dirigido.
    pub const fn entidad(&self) -> u8 {
        ((self.cab >> ENTIDAD_SHIFT) & ENTIDAD_MASK) as u8
    }

    /// La matriz dentro de la entidad.
    pub const fn matriz(&self) -> u8 {
        ((self.cab >> MATRIZ_SHIFT) & MATRIZ_MASK) as u8
    }

    /// La casilla dentro de la matriz (0..31).
    pub const fn casilla(&self) -> u8 {
        ((self.cab >> CASILLA_SHIFT) & CASILLA_MASK) as u8
    }

    /// Qué es el dato (`FORMATO_*`).
    pub const fn formato(&self) -> u8 {
        ((self.cab >> FORMATO_SHIFT) & FORMATO_MASK) as u8
    }

    /// 0 = la más urgente.
    pub const fn jerarquia(&self) -> u8 {
        ((self.cab >> JERARQUIA_SHIFT) & JERARQUIA_MASK) as u8
    }

    /// Los mismos datos con otra jerarquía.
    pub const fn con_jerarquia(self, j: u8) -> Self {
        Self { cab: (self.cab & !(JERARQUIA_MASK << JERARQUIA_SHIFT)) | ((j as u32) & JERARQUIA_MASK) << JERARQUIA_SHIFT, ..self }
    }

    pub const fn flags(&self) -> u32 {
        self.cab & FLAGS_MASK
    }

    /// Las 7 señales del byte de control.
    pub const fn senales(&self) -> u8 {
        self.control & CONTROL_SENALES
    }

    /// ¿Sigue otro paquete de la misma tanda?
    pub const fn sigue(&self) -> bool {
        self.control & CONTROL_SIGUE != 0
    }

    /// Los mismos datos con otro byte de control.
    pub const fn con_control(self, control: u8) -> Self {
        Self { control, ..self }
    }

    /// Pedido a una entidad y matriz, con un dato entero.
    pub const fn request(entidad: u8, matriz: u8, dato: u128) -> Self {
        Self { cab: cabecera(TIPO_REQUEST, entidad, matriz, FORMATO_ENTERO, 0), control: 0, dato }
    }

    /// Pedido con flags de cómputo (`logica::COMPUTO_*`) y un dato entero.
    pub const fn request_con_flags(entidad: u8, matriz: u8, flags: u32, dato: u128) -> Self {
        Self { cab: cabecera(TIPO_REQUEST, entidad, matriz, FORMATO_ENTERO, flags), control: 0, dato }
    }

    /// Respuesta a un pedido: misma entidad y matriz, con el resultado.
    pub const fn responder(pedido: Evento, dato: u128) -> Self {
        Self { cab: cabecera(TIPO_RESPONSE, pedido.entidad(), pedido.matriz(), FORMATO_ENTERO, 0), control: 0, dato }
    }

    /// Aviso de sistema «la capa `capa` del objeto `entidad` cambió» (capa 0 =
    /// transformación, 1..=6 = las demás; la 7 entra en la cabecera, pero un objeto tiene 7
    /// capas, de la 0 a la 6). El dato lleva la máscara de la capa,
    /// así varios avisos del mismo objeto se pueden sumar con un OR sin perder nada.
    /// Una capa de 8 en adelante no entra en la cabecera: da un evento nulo (no válido).
    pub const fn cambio_capa(entidad: u8, capa: u8) -> Self {
        if capa as u32 > MATRIZ_MASK {
            return Self::nulo();
        }
        Self { cab: cabecera(TIPO_SISTEMA, entidad, capa, FORMATO_BITS, 0), control: 0, dato: 1u128 << capa }
    }

    /// Aviso de sistema «cambiaron estas casillas de la matriz `matriz` del tensor
    /// `entidad`»: el dato lleva un bit por casilla (las 32 de una matriz de 8 × 4).
    pub const fn cambio_casillas(entidad: u8, matriz: u8, casillas: u32) -> Self {
        Self { cab: cabecera(TIPO_SISTEMA, entidad, matriz, FORMATO_BITS, 0), control: 0, dato: casillas as u128 }
    }

    /// ¿Es un aviso de cambio de capa?
    pub const fn es_cambio_capa(&self) -> bool {
        self.es_valido() && self.tipo() == TIPO_SISTEMA
    }

    /// Dato de 128 bits con su formato, para la matriz `matriz` del objeto `entidad`.
    pub const fn con_valor(entidad: u8, matriz: u8, formato: u8, dato: u128) -> Self {
        Self { cab: cabecera(TIPO_DATO, entidad, matriz, formato, 0), control: 0, dato }
    }

    /// Un Q64.64 entero en un solo paquete.
    pub const fn q64(entidad: u8, matriz: u8, v: Q64) -> Self {
        Self::con_valor(entidad, matriz, FORMATO_Q64, v.0 as u128)
    }

    /// El Q64 de una casilla exacta (tensor, matriz, casilla) en un solo paquete.
    pub const fn q64_casilla(entidad: u8, matriz: u8, casilla: u8, v: Q64) -> Self {
        Self { cab: cabecera_casilla(TIPO_DATO, entidad, matriz, casilla, FORMATO_Q64, 0), control: 0, dato: v.0 as u128 }
    }

    /// El Q64, si el paquete es un dato Q64.
    pub const fn valor_q64(&self) -> Option<Q64> {
        if self.es_dato() && self.formato() == FORMATO_Q64 { Some(Q64(self.dato as i128)) } else { None }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_cabecera_guarda_cada_campo_en_su_lugar() {
        let e = Evento::request_con_flags(127, 7, 0xFF, u128::MAX).con_jerarquia(5);
        assert!(e.es_request() && e.es_valido());
        assert_eq!((e.entidad(), e.matriz(), e.casilla(), e.flags(), e.jerarquia(), e.formato()), (127, 7, 0, 0xFF, 5, FORMATO_ENTERO));
        // Los campos cubren los 32 bits sin pisarse.
        let todos = CTRL_BIT | TIPO_MASK << TIPO_SHIFT | ENTIDAD_MASK << ENTIDAD_SHIFT | MATRIZ_MASK << MATRIZ_SHIFT | CASILLA_MASK << CASILLA_SHIFT | FORMATO_MASK << FORMATO_SHIFT | JERARQUIA_MASK << JERARQUIA_SHIFT | FLAGS_MASK;
        assert_eq!(todos, u32::MAX);
        let campos = [CTRL_BIT, TIPO_MASK << TIPO_SHIFT, ENTIDAD_MASK << ENTIDAD_SHIFT, MATRIZ_MASK << MATRIZ_SHIFT, CASILLA_MASK << CASILLA_SHIFT, FORMATO_MASK << FORMATO_SHIFT, JERARQUIA_MASK << JERARQUIA_SHIFT, FLAGS_MASK];
        assert_eq!(campos.iter().map(|c| c.count_ones()).sum::<u32>(), 32, "ningún bit en dos campos");
        assert_eq!(e.dato, u128::MAX, "el dato entero (128 bits), sin máscara");
        // Un campo no pisa a los otros.
        let e = Evento::request_con_flags(0, 0, 0, 0).con_jerarquia(0);
        assert_eq!((e.entidad(), e.matriz(), e.flags(), e.jerarquia()), (0, 0, 0, 0));
        assert_eq!(Evento::request(1, 2, 3).jerarquia(), JERARQUIA_COMUN);
    }

    #[test]
    fn un_q64_entero_en_un_paquete() {
        for v in [Q64::MIN, -Q64::UNO, Q64::CERO, Q64::UNO, Q64(0x1_2345_6789_ABCD_EF01_2345_6789), Q64::MAX, Q64::de_fraccion(-12_345, 1000)] {
            let e = Evento::q64(9, 3, v);
            assert_eq!(e.valor_q64(), Some(v));
            assert_eq!((e.entidad(), e.matriz()), (9, 3));
        }
        assert_eq!(Evento::request(1, 1, 5).valor_q64(), None, "un pedido no es un Q64");
    }

    #[test]
    fn el_byte_de_control_son_7_senales_y_1() {
        let e = Evento::q64(1, 2, Q64::UNO).con_control(CONTROL_SIGUE | 0b101_0011);
        assert!(e.sigue());
        assert_eq!(e.senales(), 0b101_0011);
        assert_eq!(e.valor_q64(), Some(Q64::UNO), "el control no toca el dato");
        let e = e.con_jerarquia(2);
        assert_eq!((e.control, e.jerarquia()), (CONTROL_SIGUE | 0b101_0011, 2), "la jerarquía no toca el control");
        assert!(!Evento::q64(1, 2, Q64::UNO).sigue());
    }

    #[test]
    fn respuesta_y_aviso_de_capa() {
        let r = Evento::responder(Evento::request(7, 3, 500), 42);
        assert!(r.es_response());
        assert_eq!((r.entidad(), r.matriz(), r.dato), (7, 3, 42));
        let c = Evento::cambio_capa(12, 4);
        assert!(c.es_cambio_capa());
        assert_eq!((c.entidad(), c.matriz(), c.formato(), c.dato), (12, 4, FORMATO_BITS, 1 << 4));
        assert!(!Evento::nulo().es_valido());
        assert!(!Evento::cambio_capa(12, 8).es_valido(), "la capa 8 no entra en 3 bits");
    }

    #[test]
    fn una_casilla_exacta_y_el_aviso_de_casillas() {
        // Tensor 5, matriz 3, casilla 17: un Q64 en un paquete.
        let e = Evento::q64_casilla(5, 3, 17, Q64(-123_456_789));
        assert_eq!((e.entidad(), e.matriz(), e.casilla(), e.valor_q64()), (5, 3, 17, Some(Q64(-123_456_789))));
        for (m, c) in [(0u8, 0u8), (6, 31), (7, 31)] {
            let e = Evento::q64_casilla(127, m, c, Q64::UNO);
            assert_eq!((e.entidad(), e.matriz(), e.casilla()), (127, m, c));
        }
        // «Cambiaron las casillas 1, 4 y 17 de la matriz 3 del tensor 5».
        let a = Evento::cambio_casillas(5, 3, (1 << 1) | (1 << 4) | (1 << 17));
        assert!(a.es_cambio_capa());
        assert_eq!((a.entidad(), a.matriz(), a.formato(), a.dato), (5, 3, FORMATO_BITS, 0b10_0000_0000_0001_0010));
    }
}
