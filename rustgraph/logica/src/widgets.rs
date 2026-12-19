//! Los widgets (catálogo Widgets): cada palabra del dialecto con su carcasa. Lo que enciende,
//! qué nodo de lógica usa y si lleva opciones debajo. Un widget nunca cambia: veinte cajas son
//! una sola fila de acá; lo que cambia entre ellas vive en Relaciones.

use crate::tensor::MAX_RENGLONES;
use rustgraph_catalogo::{capa, logica, widget};

/// La carcasa de un widget.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DefWidget {
    pub numero: u8,
    /// Su nodo de lógica.
    pub logica: u8,
    /// Las capas que enciende al nacer (bit n = la capa n). El bit 7 (a la vista) lo pone su
    /// lógica: la caja nace escondida.
    pub activas: u8,
    /// Cuántas opciones puede llevar debajo (0 = ninguna).
    pub max_opciones: i64,
    /// Nace a la vista (el director le pone el bit `VIVO` al cargar). La caja no: aparece.
    pub nace_vivo: bool,
    /// Puede tener el foco (Tab lo recorre).
    pub enfocable: bool,
}

const fn bit(n: u8) -> u8 {
    1 << n
}

/// Los widgets, en el orden del catálogo.
pub const WIDGETS: [DefWidget; 2] = [
    DefWidget {
        numero: widget::CAJA,
        logica: logica::CAJA,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE) | bit(capa::RESALTADO),
        max_opciones: MAX_RENGLONES,
        nace_vivo: false,
        enfocable: false,
    },
    // El botón: el relleno y el texto (Contenido), la sombra, el borde y el anillo del foco
    // (Borde) y el resplandor (Brillo). No lleva opciones: su texto y su destino son los de su fila.
    DefWidget {
        numero: widget::BOTON,
        logica: logica::BOTON,
        activas: bit(capa::TRANSFORMACION) | bit(capa::CONTENIDO) | bit(capa::SOMBRA) | bit(capa::BORDE) | bit(capa::BRILLO),
        max_opciones: 0,
        nace_vivo: true,
        enfocable: true,
    },
];

/// La carcasa de un número (`None` si no existe).
pub const fn def(numero: u8) -> Option<DefWidget> {
    let mut i = 0;
    while i < WIDGETS.len() {
        if WIDGETS[i].numero == numero {
            return Some(WIDGETS[i]);
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodos::nodo;
    use rustgraph_catalogo::WIDGETS as CATALOGO;

    #[test]
    fn cada_widget_del_catalogo_tiene_carcasa_y_nodo() {
        for e in &CATALOGO {
            let w = def(e.numero).unwrap_or_else(|| panic!("«{}» no tiene carcasa", e.nombre));
            assert!(nodo(w.logica).is_some(), "«{}» apunta a un nodo que no existe", e.nombre);
            assert_eq!(w.activas & 0x80, 0, "«{}»: el bit 7 lo pone su lógica", e.nombre);
            assert!(w.max_opciones <= MAX_RENGLONES);
        }
        for w in &WIDGETS {
            assert!(CATALOGO.iter().any(|e| e.numero == w.numero));
        }
    }
}
