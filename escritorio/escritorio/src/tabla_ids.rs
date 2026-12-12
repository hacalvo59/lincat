//! Tabla propia de ids de las matrices de un widget.
//!
//! Un widget es un cubo de matrices fijas; cada matriz tiene una sola
//! responsabilidad. Esta tabla es el único lugar donde se define qué es cada
//! id: el registro de 64 bits del bus lleva solo el id (campo ID_MATRIZ) y
//! quien lo recibe busca aquí su propósito, su orden y su ciclo, sin abrir la
//! matriz.
//!
//! Cada widget tiene un byte de activación de 7 señales + 1 de control:
//!
//! ```text
//!   bit 7     → control (el widget está vivo y se compone)
//!   bits 0..6 → una señal por matriz: bit n = la matriz de id n está encendida
//! ```
//!
//! Por eso hay a lo sumo 7 tipos de matriz (ids 0..=6).
//!
//! - `jerarquia`: en qué orden atiende el bus los avisos de un mismo ciclo
//!   (0 primero).
//! - `ciclo`: cada cuántas vueltas t se atiende como mínimo (1 = en cada una).
//!   Lo que no se alcanza en una vuelta pasa a la siguiente; no se pierde.
//! - `z`: orden al juntar las capas (la de número más alto queda encima).
//!   `SIN_Z` = no se dibuja (la transformación mueve a las demás).

/// Cantidad de tipos de matriz: uno por señal del byte de activación.
pub const N_MATRICES: usize = 7;
/// Bit de control del byte de activación.
pub const CONTROL: u8 = 1 << 7;
/// Las 7 señales del byte de activación.
pub const SENALES: u8 = !CONTROL;
/// La matriz no se dibuja.
pub const SIN_Z: u8 = u8::MAX;

/// Ids de las matrices (el índice en la tabla y el bit en el byte de activación).
pub mod id {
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
}

/// Una fila de la tabla: campos fijos, como un registro.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DefMatriz {
    pub id: u8,
    pub nombre: &'static str,
    pub jerarquia: u8,
    pub ciclo: u8,
    pub z: u8,
}

const fn fila(id: u8, nombre: &'static str, jerarquia: u8, ciclo: u8, z: u8) -> DefMatriz {
    DefMatriz { id, nombre, jerarquia, ciclo, z }
}

/// La tabla. El índice es el id.
pub const TABLA: [DefMatriz; N_MATRICES] = [
    fila(id::TRANSFORMACION, "Transformación", 0, 1, SIN_Z),
    fila(id::CONTENIDO, "Contenido", 1, 1, 1),
    fila(id::SOMBRA, "Sombra", 3, 2, 0),
    fila(id::BORDE, "Borde", 2, 1, 2),
    fila(id::RESALTADO, "Resaltado", 2, 1, 3),
    fila(id::BRILLO, "Brillo", 4, 4, 4),
    fila(id::RESERVA, "Reserva", 5, 4, 5),
];

/// La fila de un id (`None` si no existe).
pub const fn de(id: u8) -> Option<&'static DefMatriz> {
    if (id as usize) < N_MATRICES { Some(&TABLA[id as usize]) } else { None }
}

/// ¿La matriz `id` está encendida en el byte de activación?
pub const fn encendida(activas: u8, id: u8) -> bool {
    id < N_MATRICES as u8 && activas & (1 << id) != 0
}

/// Enciende o apaga la matriz `id` (el bit de control no se toca).
pub const fn con(activas: u8, id: u8, si: bool) -> u8 {
    if id >= N_MATRICES as u8 {
        return activas;
    }
    if si { activas | (1 << id) } else { activas & !(1 << id) }
}

/// ¿Se atiende la matriz `id` en la vuelta `t`? (según su ciclo).
pub const fn toca_en(id: u8, t: u32) -> bool {
    match de(id) {
        Some(d) => t % d.ciclo as u32 == 0,
        None => false,
    }
}

/// Lo mínimo para la CNC: transformación + contenido, con el widget vivo.
pub const ACTIVAS_CNC: u8 = CONTROL | (1 << id::TRANSFORMACION) | (1 << id::CONTENIDO);
/// Para diseño: además sombra, borde, resaltado y brillo.
pub const ACTIVAS_DISENO: u8 = ACTIVAS_CNC | (1 << id::SOMBRA) | (1 << id::BORDE) | (1 << id::RESALTADO) | (1 << id::BRILLO);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_id_es_el_indice_y_entra_en_las_siete_senales() {
        for (i, d) in TABLA.iter().enumerate() {
            assert_eq!(d.id as usize, i, "{}", d.nombre);
            assert_eq!((1u8 << d.id) & CONTROL, 0, "{} pisa el bit de control", d.nombre);
            assert!(d.ciclo >= 1, "{}: ciclo 0 no se atendería nunca", d.nombre);
        }
        assert_eq!(SENALES.count_ones() as usize, N_MATRICES);
    }

    #[test]
    fn entra_en_el_campo_id_matriz_del_registro() {
        // La cabecera tiene 3 bits para la matriz (0..7).
        for d in &TABLA {
            assert!(d.id as u32 <= bus::evento_registro::MATRIZ_MASK);
            let ev = bus::evento_registro::Evento::cambio_capa(5, d.id);
            assert_eq!(ev.matriz(), d.id);
        }
    }

    #[test]
    fn la_transformacion_va_primero_y_no_se_dibuja() {
        let t = de(id::TRANSFORMACION).unwrap();
        assert_eq!(t.z, SIN_Z);
        assert!(TABLA.iter().all(|d| d.jerarquia >= t.jerarquia));
        assert!(TABLA.iter().filter(|d| d.id != id::TRANSFORMACION).all(|d| d.jerarquia > t.jerarquia));
    }

    #[test]
    fn las_z_de_lo_que_se_dibuja_no_se_repiten() {
        for a in TABLA.iter().filter(|d| d.z != SIN_Z) {
            assert_eq!(TABLA.iter().filter(|b| b.z == a.z).count(), 1, "{}", a.nombre);
        }
        // La sombra queda debajo del contenido y el brillo encima.
        assert!(de(id::SOMBRA).unwrap().z < de(id::CONTENIDO).unwrap().z);
        assert!(de(id::BRILLO).unwrap().z > de(id::CONTENIDO).unwrap().z);
    }

    #[test]
    fn encender_y_apagar_no_toca_el_control() {
        let a = con(CONTROL, id::SOMBRA, true);
        assert!(encendida(a, id::SOMBRA) && a & CONTROL != 0);
        let a = con(a, id::SOMBRA, false);
        assert_eq!(a, CONTROL);
        assert_eq!(con(a, 7, true), a, "el 7 es el control, no una matriz");
        assert!(!encendida(0xFF, 9));
    }

    #[test]
    fn cnc_enciende_lo_minimo() {
        assert!(encendida(ACTIVAS_CNC, id::TRANSFORMACION) && encendida(ACTIVAS_CNC, id::CONTENIDO));
        assert!(!encendida(ACTIVAS_CNC, id::SOMBRA) && !encendida(ACTIVAS_CNC, id::BRILLO));
        assert_eq!(ACTIVAS_DISENO & ACTIVAS_CNC, ACTIVAS_CNC);
    }

    #[test]
    fn el_ciclo_decide_en_que_vueltas_se_atiende() {
        assert!((0..8).all(|t| toca_en(id::CONTENIDO, t)));
        assert_eq!((0..8).filter(|&t| toca_en(id::SOMBRA, t)).count(), 4);
        assert_eq!((0..8).filter(|&t| toca_en(id::BRILLO, t)).count(), 2);
        assert!(!toca_en(40, 0));
    }
}
