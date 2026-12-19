//! tabla: la tabla de ids. Constante: todos la consultan y nadie
//! la escribe. Es un bloque propio (La norma: «la tabla ordena»): no depende de nadie; la
//! usan la biblioteca de funciones finitas, el tensor y las apps.
//!
//! El tensor tiene 7 matrices con **posición fija**; cada posición hace una sola operación
//! y **el id elige la variante**. Los 3 bits altos del id (de 7) son la posición, los 4 bajos
//! la variante: mirando el id se sabe de qué posición es. La posición 7 no existe en el
//! tensor: son las funciones de carga (llenan datos, no corren en el tick).
#![no_std]

/// Los catálogos de ids de LINCAT (clave = catálogo + número), en un solo lugar.
pub mod catalogo;

/// Las posiciones del tensor (decididas el 2026-11-30).
pub mod pos {
    /// Control o dirección: no tiene medidas. Dice qué id lleva cada posición, qué está
    /// encendido, los flags y qué tabla lee cada posición; el resto de sus casillas quedan
    /// para direccionar.
    pub const CONTROL: u8 = 0;
    pub const ROTA: u8 = 1;
    pub const ELEVA: u8 = 2;
    pub const PASO: u8 = 3;
    pub const ANGULO: u8 = 4;
    pub const PROFUNDIDAD: u8 = 5;
    pub const TRAYECTORIA: u8 = 6;
    /// No es una posición del tensor: las funciones de carga.
    pub const CARGA: u8 = 7;
}

/// La posición de un id (sus 3 bits altos de los 7).
pub const fn posicion(id: u8) -> u8 {
    (id >> 4) & 0x7
}

/// Ids: posición × 16 + variante.
pub mod id {
    /// Control básico.
    pub const CONTROL: u8 = 0x00;
    /// Rota: lee una tabla de una vuelta (2ⁿ puntos) con un offset, alrededor de un pivote.
    pub const VUELTA: u8 = 0x10;
    /// Eleva: la Z sube o baja una cantidad repartida en n ticks (suma de bits).
    pub const SUMA: u8 = 0x20;
    /// Eleva: el perfil, la altura leída en t (quiebres; entre dos, recta; dos en el mismo t, un
    /// salto). Rampas, niveles y puentes de un contorno en un solo dato.
    pub const PERFIL: u8 = 0x21;
    /// Eleva: el escalón, la profundidad de la pasada: z = máx(paso·(pasada + 1), tope), con la
    /// pasada en los bits altos del contador (el contador como dirección).
    pub const ESCALON: u8 = 0x22;
    /// Paso: el punto se corre un desplazamiento en XY repartido en n ticks (suma de bits
    /// en X y en Y): de fila en fila, de pasada en pasada.
    pub const PASO_XY: u8 = 0x30;
    /// Ángulo: rosca cónica, en la vuelta t resta t·b.
    pub const CONICA: u8 = 0x40;
    /// Ángulo: el dado, una de las 24 orientaciones exactas (intercambiar ejes y cambiar signos,
    /// 5 bits) y el apoyo. Lleva el maquinado a cualquier cara sin seno ni coseno.
    pub const DADO: u8 = 0x41;
    /// Ángulo: la maya, el lienzo desplegado del cubo; los bits altos de la posición eligen la
    /// celda y su byte (cara, giro, espejo, sentido) la lleva a su cara.
    pub const MAYA: u8 = 0x42;
    /// Profundidad: la Z queda entre un mínimo y un máximo.
    pub const TOPE: u8 = 0x50;
    /// Profundidad: el tope y, encima, un piso que sube en cada puente (la pieza queda
    /// sujeta). Lee la posición sobre el camino de la Cadena.
    pub const PUENTES: u8 = 0x51;
    /// Trayectoria: ciclos de agujeros (la palabra del G-code está en la tabla).
    pub const TALADRADO: u8 = 0x60;
    pub const ESPERA: u8 = 0x61;
    pub const PICOTEO: u8 = 0x62;
    pub const ROMPEVIRUTAS: u8 = 0x63;
    pub const ROSCADO: u8 = 0x64;
    pub const MANDRINADO: u8 = 0x65;
    pub const MANDRINADO_PARADA: u8 = 0x66;
    /// Picoteo expandido con retiro de viruta (sube sobre la superficie entre picotazos).
    pub const PICOTEO_RETIRO: u8 = 0x67;
    /// Trayectoria: recorre la cadena de líneas y arcos de la pieza (acople con la pieza).
    /// Un tick es 1 µm de camino; el tensor lleva la posición S y la pieza da el punto.
    pub const CADENA: u8 = 0x68;
    /// Trayectoria: seguir, el paquete del carril vecino más un corrimiento (el acople).
    pub const SEGUIR: u8 = 0x69;
    /// Trayectoria: la forma, los tramos (recta, arco, arco de tabla, elipse) leídos con t
    /// dentro de la vuelta; abierta, se queda en su punta.
    pub const FORMA: u8 = 0x6A;
    /// Trayectoria: la secuencia, una sola lectura para rectas, curvas y alturas (los bits altos
    /// eligen el par de casillas, los bajos ubican entre las dos; el dado por octavo y el marco).
    pub const SECUENCIA: u8 = 0x6B;
    /// Trayectoria: la dirección, el contador partido en campos (pasada, carril, pedazo,
    /// posición): un carril de cubos recorre el trabajo entero de una cara, con el punto de
    /// partida de cada carril cerrado.
    pub const DIRECCION: u8 = 0x6C;
    /// Carga: la tabla de una vuelta de un radio (Tamaño).
    pub const TAMANO: u8 = 0x70;
    /// Carga: los radios de las pasadas de una rosca ISO.
    pub const RADIOS_ROSCA: u8 = 0x71;
    /// Carga: el orden de una lista de puntos.
    pub const ORDEN: u8 = 0x72;
    /// Carga: las profundidades de las pasadas (desbaste y acabado).
    pub const NIVELES: u8 = 0x73;
    /// Carga: glifo → forma. Los comandos de una letra de la fuente vectorial (M, L, A, D) a
    /// tramos en Q64 (rectas y elipses; el punto, un tramo quieto), un trazo continuo por forma.
    pub const GLIFO: u8 = 0x74;
    /// La suma de bits (la lectura con offset y la suma repartida que usan todos).
    pub const BITS: u8 = 0x7F;
}

/// Los flags del tensor: 16 bits (desde el 2026-12-05; antes 7 + 1), en la misma casilla de
/// 64 bits de la matriz 0, como una palabra de control del bus. Lo que es sí o no va acá, nunca
/// en una matriz. Bits 0–6 y 8–15: modos; bit 7: vivo. Lo nuevo entra en los libres, para
/// todos.
pub mod flag {
    /// El tensor está vivo.
    pub const CONTROL: u16 = 1 << 7;
    /// 0 = antihorario (G3), 1 = horario (G2).
    pub const HORARIO: u16 = 1 << 0;
    /// 0 = asignar (absoluto, G90), 1 = sumar (incremental, G91).
    pub const INCREMENTAL: u16 = 1 << 1;
    /// Espejo (G51.1).
    pub const ESPEJO: u16 = 1 << 2;
    /// 0 = izquierda (G41), 1 = derecha (G42).
    pub const DERECHA: u16 = 1 << 3;
    /// Hacia afuera: rosca exterior, offset hacia afuera.
    pub const AFUERA: u16 = 1 << 4;
    /// Retorno al plano R (G99); si no, al nivel inicial (G98).
    pub const RETORNO_R: u16 = 1 << 5;
    /// La cadena se recorre hacia atrás (la S baja).
    pub const ATRAS: u16 = 1 << 6;
    /// Movimiento rápido (sin cortar): el avance es el máximo de la máquina.
    pub const RAPIDO: u16 = 1 << 8;
}

/// Qué hace un id.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Clase {
    /// Una matriz del tensor: corre en cada tick, con la suma de bits.
    Capa,
    /// Solo carga datos (una tabla, unos radios, un orden, unos niveles).
    Carga,
}

/// La clase de un id: las posiciones 0 a 6 son capas, la 7 cargas.
pub const fn clase(id: u8) -> Clase {
    if posicion(id) == pos::CARGA { Clase::Carga } else { Clase::Capa }
}

/// Una fila de la tabla: campos fijos, como un registro.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DefFuncion {
    pub id: u8,
    /// Nombre en el dialecto.
    pub nombre: &'static str,
    /// Las palabras del G-code con las que se corresponde ("" si ninguna).
    pub gcode: &'static str,
}

const fn fila(id: u8, nombre: &'static str, gcode: &'static str) -> DefFuncion {
    DefFuncion { id, nombre, gcode }
}

/// La tabla, ordenada por id.
pub const TABLA: [DefFuncion; 30] = [
    fila(id::CONTROL, "Control", ""),
    fila(id::VUELTA, "Vuelta", "G2 G3 I J"),
    fila(id::SUMA, "Suma en Z", "Z"),
    fila(id::PERFIL, "Perfil", "Z"),
    fila(id::ESCALON, "Escalón", "Z"),
    fila(id::PASO_XY, "Paso en XY", "X Y"),
    fila(id::CONICA, "Cónica", ""),
    fila(id::DADO, "Dado", ""),
    fila(id::MAYA, "Maya", "G17 G18 G19"),
    fila(id::TOPE, "Tope en Z", ""),
    fila(id::PUENTES, "Tope con puentes", ""),
    fila(id::TALADRADO, "Taladrado", "G81"),
    fila(id::ESPERA, "Taladrado con espera", "G82"),
    fila(id::PICOTEO, "Picoteo", "G83"),
    fila(id::ROMPEVIRUTAS, "Rompevirutas", "G73"),
    fila(id::ROSCADO, "Roscado con macho", "G84"),
    fila(id::MANDRINADO, "Mandrinado", "G85"),
    fila(id::MANDRINADO_PARADA, "Mandrinado con parada", "G86"),
    fila(id::PICOTEO_RETIRO, "Picoteo con retiro", "G83"),
    fila(id::CADENA, "Cadena", "G1 G2 G3"),
    fila(id::SEGUIR, "Seguir", ""),
    fila(id::FORMA, "Forma", "G1 G2 G3"),
    fila(id::SECUENCIA, "Secuencia", "G1 G2 G3 Z"),
    fila(id::DIRECCION, "Dirección", "G0 G1 G2 G3"),
    fila(id::TAMANO, "Tamaño", ""),
    fila(id::RADIOS_ROSCA, "Radios de rosca", ""),
    fila(id::ORDEN, "Orden de puntos", ""),
    fila(id::NIVELES, "Niveles", ""),
    fila(id::GLIFO, "Glifo a forma", ""),
    fila(id::BITS, "Suma de bits", ""),
];

/// La fila de un id (`None` si no existe).
pub const fn de(id: u8) -> Option<&'static DefFuncion> {
    let mut i = 0;
    while i < TABLA.len() {
        if TABLA[i].id == id {
            return Some(&TABLA[i]);
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_unicos_ordenados_y_de_siete_bits() {
        for w in TABLA.windows(2) {
            assert!(w[0].id < w[1].id, "{} y {}", w[0].nombre, w[1].nombre);
        }
        assert!(TABLA.iter().all(|d| d.id <= 0x7F));
        assert!(TABLA.iter().all(|d| de(d.id) == Some(d)));
        assert_eq!(de(0x7E), None);
    }

    #[test]
    fn cada_id_en_su_posicion() {
        assert_eq!(posicion(id::CONTROL), pos::CONTROL);
        assert_eq!(posicion(id::VUELTA), pos::ROTA);
        assert_eq!(posicion(id::SUMA), pos::ELEVA);
        assert_eq!(posicion(id::PASO_XY), pos::PASO);
        assert_eq!(posicion(id::CONICA), pos::ANGULO);
        assert_eq!(posicion(id::TOPE), pos::PROFUNDIDAD);
        assert_eq!(posicion(id::PUENTES), pos::PROFUNDIDAD);
        assert_eq!(posicion(id::CADENA), pos::TRAYECTORIA);
        for i in id::TALADRADO..=id::PICOTEO_RETIRO {
            assert_eq!(posicion(i), pos::TRAYECTORIA);
            assert!(de(i).unwrap().gcode.starts_with('G'));
        }
        for i in [id::TAMANO, id::RADIOS_ROSCA, id::ORDEN, id::NIVELES, id::BITS] {
            assert_eq!(clase(i), Clase::Carga, "{}", de(i).unwrap().nombre);
        }
        assert_eq!(clase(id::VUELTA), Clase::Capa);
    }

    #[test]
    fn los_flags_no_se_pisan_ni_pisan_el_control() {
        let todos = [flag::HORARIO, flag::INCREMENTAL, flag::ESPEJO, flag::DERECHA, flag::AFUERA, flag::RETORNO_R, flag::ATRAS, flag::RAPIDO];
        let mut suma = 0u16;
        for b in todos {
            assert_eq!(b.count_ones(), 1);
            assert_eq!(suma & b, 0);
            suma |= b;
        }
        assert_eq!(suma & flag::CONTROL, 0);
    }
}
