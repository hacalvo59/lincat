
// ── Flags de comportamiento del computo base ────────────────────────

#[cfg(test)]
use bus::evento_registro::Evento;

pub const COMPUTO_LINEA:   u32 = 1 << 0;
pub const COMPUTO_ARCO:    u32 = 1 << 1;
pub const COMPUTO_CERRADO: u32 = 1 << 2;
pub const COMPUTO_SUAVE:   u32 = 1 << 3;
pub const COMPUTO_ROTAR:   u32 = 1 << 4;
pub const COMPUTO_ESCALAR: u32 = 1 << 5;
pub const COMPUTO_TRASLADAR: u32 = 1 << 6;

// ── Firma única de la función de lógica ─────────────────────────────

pub type FnCalculo = fn(flags: u32, dato: u32, salida: &mut u32) -> bool;

// ── Regla de la tabla única ─────────────────────────────────────────

pub struct Regla {
    pub mascara: u32,
    pub valor:   u32,
    pub ejecutar: FnCalculo,
}

// ── Función maestra: computo base compartido por todos los flags ───

pub fn computo_base(flags: u32, dato: u32, salida: &mut u32) -> bool {
    if dato == 0 {
        return false;
    }

    let mut resultado: u32 = dato;

    // Cada flag activa una parte del computo base sin reescribir nada.
    if (flags & COMPUTO_LINEA) != 0 {
        resultado = resultado.wrapping_add(10); // ejemplo: comportamiento línea
    }

    if (flags & COMPUTO_ARCO) != 0 {
        resultado = resultado.wrapping_add(20); // ejemplo: comportamiento arco
    }

    if (flags & COMPUTO_CERRADO) != 0 {
        resultado = resultado.wrapping_sub(5);  // ejemplo: cierre de figura
    }

    if (flags & COMPUTO_SUAVE) != 0 {
        resultado = resultado / 2;              // ejemplo: suavizado
    }

    if (flags & COMPUTO_ROTAR) != 0 {
        resultado = resultado.rotate_left(1);   // ejemplo: rotación de bits
    }

    if (flags & COMPUTO_ESCALAR) != 0 {
        resultado = resultado.wrapping_mul(2);  // ejemplo: escalado
    }

    if (flags & COMPUTO_TRASLADAR) != 0 {
        resultado = resultado.wrapping_add(100); // ejemplo: desplazamiento
    }

    *salida = resultado;
    true
}

// ── Tabla única para TODO el ecosistema ─────────────────────────────

pub const TABLA_LOGICA: &[Regla] = &[
    Regla {
        mascara: COMPUTO_LINEA | COMPUTO_ARCO | COMPUTO_CERRADO | COMPUTO_SUAVE
            | COMPUTO_ROTAR | COMPUTO_ESCALAR | COMPUTO_TRASLADAR,
        valor:   0, // acepta cualquier combinación de los flags definidos
        ejecutar: computo_base,
    },
];

pub const N_REGLAS: usize = TABLA_LOGICA.len();

// ── Dispatch: la tabla decide qué función llamar ────────────────────

pub fn ejecutar_logica(flags: u32, dato: u32) -> Option<u32> {
    let mut salida: u32 = 0;
    let mut i = 0;
    while i < N_REGLAS {
        let regla = &TABLA_LOGICA[i];
        // Si algún bit de la máscara está activo en flags, ejecuta la regla.
        if (flags & regla.mascara) != 0 {
            if (regla.ejecutar)(flags, dato, &mut salida) {
                return Some(salida);
            }
        }
        i += 1;
    }
    None
}

// ── Tests ───────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evento_tiene_tamano_fijo_de_32_bytes() {
        // Desde el 2026-12-12: un Q64 entero en un paquete.
        assert_eq!(core::mem::size_of::<Evento>(), 32, "cabecera 32 + control 8 + dato 128");
    }

    #[test]
    fn armar_y_leer_evento_request() {
        let ev = Evento::request(5, 3, 12345);
        assert!(ev.es_valido());
        assert_eq!(ev.entidad(), 5);
        assert_eq!(ev.matriz(), 3);
        assert_eq!(ev.dato, 12345);
    }

    #[test]
    fn computo_base_solo_linea() {
        let mut salida: u32 = 0;
        let ok = computo_base(COMPUTO_LINEA, 100, &mut salida);
        assert!(ok);
        assert_eq!(salida, 110); // 100 + 10
    }

    #[test]
    fn computo_base_linea_y_arco_comparten_base() {
        let mut salida: u32 = 0;
        let ok = computo_base(COMPUTO_LINEA | COMPUTO_ARCO, 100, &mut salida);
        assert!(ok);
        assert_eq!(salida, 130); // 100 + 10 + 20
    }

    #[test]
    fn tabla_logica_devuelve_resultado() {
        let resultado = ejecutar_logica(COMPUTO_LINEA | COMPUTO_ARCO, 100);
        assert_eq!(resultado, Some(130));
    }

    #[test]
    fn tabla_logica_sin_flags_devuelve_none() {
        let resultado = ejecutar_logica(0, 100);
        assert_eq!(resultado, None);
    }

    #[test]
    fn computo_base_solo_rotar() {
        let mut salida: u32 = 0;
        let ok = computo_base(COMPUTO_ROTAR, 1, &mut salida);
        assert!(ok);
        assert_eq!(salida, 2); // rotate_left(1) de 1 = 2
    }

    #[test]
    fn computo_base_solo_escalar() {
        let mut salida: u32 = 0;
        let ok = computo_base(COMPUTO_ESCALAR, 100, &mut salida);
        assert!(ok);
        assert_eq!(salida, 200); // 100 * 2
    }

    #[test]
    fn computo_base_solo_trasladar() {
        let mut salida: u32 = 0;
        let ok = computo_base(COMPUTO_TRASLADAR, 100, &mut salida);
        assert!(ok);
        assert_eq!(salida, 200); // 100 + 100
    }

    #[test]
    fn computo_base_todos_los_flags() {
        let mut salida: u32 = 0;
        let todos = COMPUTO_LINEA | COMPUTO_ARCO | COMPUTO_CERRADO | COMPUTO_SUAVE
            | COMPUTO_ROTAR | COMPUTO_ESCALAR | COMPUTO_TRASLADAR;
        let ok = computo_base(todos, 100, &mut salida);
        assert!(ok);
        // 100 + 10 + 20 - 5 = 125; / 2 = 62; rotate_left(1) de 62 = 124; * 2 = 248; + 100 = 348
        assert_eq!(salida, 348);
    }

    #[test]
    fn tabla_logica_con_nuevos_flags() {
        let resultado = ejecutar_logica(COMPUTO_ROTAR | COMPUTO_ESCALAR, 50);
        assert_eq!(resultado, Some(200)); // rotate_left(1) de 50 = 100; * 2 = 200
    }
}
