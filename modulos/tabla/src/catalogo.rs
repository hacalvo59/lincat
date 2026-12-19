//! catalogo: los catálogos de ids de LINCAT, en un solo lugar (La norma, 7 bis, «Cerrado el
//! 2026-12-19»).
//!
//! **Clave = catálogo + número.** Un byte dice el catálogo y otro el número dentro de él. Nadie
//! más define ids: quien necesita uno lo busca acá.
//!
//! - Una clave significa siempre lo mismo. Si un proceso cambia lo que hace, lleva un número
//!   nuevo y el viejo queda como estaba. Si solo se mejora y da lo mismo, conserva su número.
//! - La versión no va en la clave: es una sola, la de todos los catálogos juntos
//!   ([`VERSION`]), y el director la revisa al cargar.
//! - **La entidad del bus no es una clave.** La clave dice qué *es* algo («botón»); la entidad
//!   (7 bits de la cabecera) dice *cuál* es («el botón Guardar de esta ventana»), o sea su fila
//!   en la tabla de Relaciones.
//!
//! Widgets, Funciones, Recetas y Avisos se llenan en los pasos 2 y 3 de «Cómo se construye».

/// La versión de todos los catálogos juntos. Sube cuando se agrega un número; nunca se cambia
/// lo que un número ya significa.
pub const VERSION: u16 = 1;

/// Los catálogos.
pub mod cat {
    /// Cada palabra del dialecto: caja, botón, deslizador…
    pub const WIDGETS: u8 = 0;
    /// Cada proceso de la interfaz (resaltar, esconder…) y los nodos.
    pub const FUNCIONES: u8 = 1;
    /// Cada receta de la Lógica: qué funciones, en qué orden.
    pub const RECETAS: u8 = 2;
    /// Las 7 matrices del widget (transformación, contenido, sombra…).
    pub const CAPAS: u8 = 3;
    /// Las funciones del tensor del CAM: posición × 16 + variante (`crate::id`).
    pub const TENSOR: u8 = 4;
    /// Cada bit del aviso de un widget (tocado, cambió el valor…).
    pub const AVISOS: u8 = 5;
}

/// Cantidad de catálogos.
pub const N_CATALOGOS: u8 = 6;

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

/// Los catálogos que se llenan en los pasos 2 y 3.
pub const WIDGETS: [Entrada; 0] = [];
pub const FUNCIONES: [Entrada; 0] = [];
pub const RECETAS: [Entrada; 0] = [];
pub const AVISOS: [Entrada; 0] = [];

/// Las filas de un catálogo hecho de [`Entrada`] (`None` para Tensor, que tiene su propia
/// tabla con el G-code, y para un catálogo que no existe).
const fn filas(catalogo: u8) -> Option<&'static [Entrada]> {
    match catalogo {
        cat::WIDGETS => Some(&WIDGETS),
        cat::FUNCIONES => Some(&FUNCIONES),
        cat::RECETAS => Some(&RECETAS),
        cat::CAPAS => Some(&CAPAS),
        cat::AVISOS => Some(&AVISOS),
        _ => None,
    }
}

/// El nombre de una clave, o `None` si no existe.
pub const fn nombre(c: Clave) -> Option<&'static str> {
    if c.catalogo() == cat::TENSOR {
        return match crate::de(c.numero()) {
            Some(d) => Some(d.nombre),
            None => None,
        };
    }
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
    if catalogo == cat::TENSOR {
        return crate::TABLA.iter().find(|d| d.nombre == palabra).map(|d| Clave::nueva(catalogo, d.id));
    }
    filas(catalogo)?.iter().find(|e| e.nombre == palabra).map(|e| Clave::nueva(catalogo, e.numero))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    /// Todas las filas de un catálogo como (número, nombre).
    fn todas(catalogo: u8) -> std::vec::Vec<(u8, &'static str)> {
        if catalogo == cat::TENSOR {
            return crate::TABLA.iter().map(|d| (d.id, d.nombre)).collect();
        }
        filas(catalogo).unwrap().iter().map(|e| (e.numero, e.nombre)).collect()
    }

    #[test]
    fn los_catalogos_son_distintos_y_estan_todos() {
        let c = [cat::WIDGETS, cat::FUNCIONES, cat::RECETAS, cat::CAPAS, cat::TENSOR, cat::AVISOS];
        assert_eq!(c.len(), N_CATALOGOS as usize);
        for (i, a) in c.iter().enumerate() {
            assert_eq!(*a as usize, i, "los catálogos van seguidos desde 0");
        }
        assert_eq!(filas(N_CATALOGOS), None);
    }

    #[test]
    fn la_clave_guarda_catalogo_y_numero() {
        let k = Clave::nueva(cat::TENSOR, crate::id::CADENA);
        assert_eq!((k.catalogo(), k.numero()), (cat::TENSOR, crate::id::CADENA));
        assert_eq!(Clave::de_bits(k.bits()), k);
        assert_ne!(Clave::nueva(cat::CAPAS, 1), Clave::nueva(cat::TENSOR, 1), "el mismo número en otro catálogo es otra clave");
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
    fn lo_que_no_existe_se_dice() {
        assert_eq!(nombre(Clave::nueva(cat::CAPAS, 7)), None);
        assert_eq!(nombre(Clave::nueva(cat::TENSOR, 0x7E)), None);
        assert_eq!(nombre(Clave::nueva(N_CATALOGOS, 0)), None);
        assert!(!existe(Clave::nueva(cat::WIDGETS, 0)), "Widgets todavía está vacío");
        assert_eq!(buscar(cat::CAPAS, "Sombrero"), None);
        assert_eq!(buscar(cat::TENSOR, "Cadena"), Some(Clave::nueva(cat::TENSOR, crate::id::CADENA)));
    }
}
