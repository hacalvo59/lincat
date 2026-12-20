//! Los nodos de lógica (catálogo Lógica): ante un widget, qué funciones corren y en qué
//! orden. Es la receta, no la cocina: solo números del catálogo de Funciones, sin código propio.
//! Varios widgets pueden compartir un nodo (el botón y la opción de un menú se ven distinto pero
//! hacen lo mismo).
//!
//! Corren en cada vuelta del ciclo T, en orden fijo: tiempo constante y el mismo resultado
//! siempre. Los nodos como los de un autómata (Y/O, temporizadores, flancos…) serán funciones
//! más del catálogo, encadenadas acá del mismo modo.

use rustgraph_catalogo::{funcion as f, logica};

/// Funciones a lo sumo en un nodo.
pub const MAX_FUNCIONES: usize = 32;

/// Un nodo: su número en el catálogo Lógica y sus funciones en orden.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Nodo {
    pub numero: u8,
    pub funciones: &'static [u8],
}

/// Los nodos, en el orden del catálogo.
pub const NODOS: [Nodo; 23] = [Nodo {
    numero: logica::CAJA,
    // Primero se mira dónde está el puntero; después lo que hace un clic o una tecla; después
    // aparecer o esconderse con el movimiento; al final lo que se ve (marcar y resaltar).
    funciones: &[
        f::ENCIMA,
        f::CERCA,
        f::TOMAR,
        f::TOCAR,
        f::ESCONDER_AL_TOCAR,
        f::ESCONDER_CLIC_AFUERA,
        f::ESCONDER_CON_ESC,
        f::APARECER_CERCA,
        f::ESCONDER_LEJOS,
        f::MARCAR_RENGLON,
        f::RESALTAR_MARCADO,
    ],
},
Nodo {
    numero: logica::BOTON,
    // Primero dónde está el puntero; después si el suceso es suyo; soltar antes que presionar
    // (soltar encima de lo hundido es tocar, y recién después se levanta); al final, Enter.
    funciones: &[f::ENCIMA, f::TOMAR_ENCIMA_O_FOCO, f::TOCAR_AL_SOLTAR, f::PRESIONAR, f::TOCAR_CON_ENTER],
},
Nodo {
    numero: logica::ETIQUETA,
    // Una etiqueta no hace nada: solo sabe si el puntero está encima (para una ayuda, después).
    funciones: &[f::ENCIMA],
},
Nodo {
    numero: logica::CASILLA,
    // Dónde está el puntero; si el suceso es suyo; y darse vuelta (con el clic o con Espacio).
    funciones: &[f::ENCIMA, f::TOMAR_ENCIMA, f::ALTERNAR],
},
Nodo {
    numero: logica::DESLIZADOR,
    // Dónde está el puntero; si el suceso es suyo; hundirse (o levantarse al soltar); y
    // deslizar: con el clic, arrastrando lo hundido o con las flechas.
    funciones: &[f::ENCIMA, f::TOMAR_ENCIMA, f::PRESIONAR, f::DESLIZAR],
},
Nodo {
    numero: logica::DESPLEGABLE,
    // Dónde está el puntero; si el suceso es suyo (encima o sobre la lista); elegir en la lista
    // antes que abrir y cerrar (el clic que elige ya la cerró); las flechas; lo elegido es el
    // valor; la rueda corre la lista abierta (si no entran todas); al final lo que se ve (marcar
    // y resaltar en la lista).
    funciones: &[
        f::ENCIMA,
        f::TOMAR_CON_LISTA,
        f::ELEGIR_EN_LISTA,
        f::ABRIR_Y_CERRAR,
        f::ELEGIR_CON_FLECHAS,
        f::ELEGIDO_ES_VALOR,
        f::CORRER_LA_LISTA_CON_LA_RUEDA,
        f::MARCAR_EN_LISTA,
        f::RESALTAR_MARCADO,
    ],
},
Nodo {
    numero: logica::MENU,
    // Como la desplegable, sin valor: cada renglón lleva a su función («tocado»).
    funciones: &[f::ENCIMA, f::TOMAR_CON_LISTA, f::ELEGIR_EN_LISTA, f::ABRIR_Y_CERRAR, f::MARCAR_EN_LISTA, f::RESALTAR_MARCADO],
},
Nodo {
    numero: logica::FONDO,
    // Un fondo toma el ratón que le cae encima: lo de abajo no lo ve. Lo de adentro va declarado
    // después, así que está más arriba y lo ve primero.
    funciones: &[f::ENCIMA, f::TOMAR_ENCIMA],
},
Nodo {
    numero: logica::VENTANA,
    // Un fondo, y el clic en el botón de cerrar avisa.
    funciones: &[f::ENCIMA, f::TOMAR_ENCIMA, f::TOCAR_EN_ZONA],
},
Nodo {
    numero: logica::DESPLAZABLE,
    // Un fondo que se corre con las flechas mientras el puntero está encima.
    funciones: &[f::ENCIMA, f::TOMAR_ENCIMA, f::DESPLAZAR],
},
Nodo {
    numero: logica::CONTEXTUAL,
    // Dónde está el puntero; si el suceso es suyo; elegir (con el clic, o marcar con las
    // flechas y Enter) antes de esconderse al tocar; esconderse con un clic afuera o Esc;
    // aparecer con el clic derecho (después de esconderse: un clic derecho en otro lado lo
    // lleva ahí); al final lo que se ve.
    funciones: &[
        f::ENCIMA,
        f::TOMAR,
        f::TOCAR,
        f::MARCAR_CON_FLECHAS,
        f::TOCAR_MARCADO_CON_ENTER,
        f::ESCONDER_AL_TOCAR,
        f::ESCONDER_CLIC_AFUERA,
        f::ESCONDER_CON_ESC,
        f::APARECER_EN_EL_PUNTERO,
        f::MARCAR_RENGLON,
        f::RESALTAR_MARCADO,
    ],
},
Nodo {
    numero: logica::TITULO,
    // Como el menú: dónde está el puntero; si el suceso es suyo (encima o sobre la lista);
    // elegir en la lista antes que abrir y cerrar; las flechas y Enter con la lista abierta; al
    // final lo que se ve. Pasar a otro título lo hace el director.
    funciones: &[
        f::ENCIMA,
        f::TOMAR_CON_LISTA,
        f::ELEGIR_EN_LISTA,
        f::ABRIR_Y_CERRAR,
        f::MARCAR_CON_FLECHAS,
        f::TOCAR_MARCADO_CON_ENTER,
        f::MARCAR_EN_LISTA,
        f::RESALTAR_MARCADO,
    ],
},
Nodo {
    numero: logica::PESTANAS,
    // Dónde está el puntero y si el suceso es suyo; qué pestaña marca; soltar (arrastrar) antes
    // que apretar; los clics; la rueda; y al final, que la elegida se vea.
    funciones: &[
        f::ENCIMA,
        f::TOMAR_ENCIMA,
        f::MARCAR_PESTANA,
        f::ARRASTRAR_PESTANA,
        f::TOCAR_PESTANA,
        f::CERRAR_CON_EL_MEDIO,
        f::MENU_DE_LA_PESTANA,
        f::CORRER_PESTANAS_CON_LA_RUEDA,
        f::TRAER_LA_ELEGIDA,
    ],
},
Nodo {
    numero: logica::LISTA,
    // Dónde está el puntero y si el suceso es suyo; qué fila marca; el foco antes que elegir
    // (el clic que elige también enfoca); el menú; la rueda; las teclas; y al final, no correr
    // de más.
    funciones: &[
        f::ENCIMA,
        f::TOMAR_ENCIMA,
        f::MARCAR_FILA,
        f::ENFOCAR_CON_CLIC,
        f::ELEGIR_FILA,
        f::MENU_DE_LA_FILA,
        f::CORRER_FILAS_CON_LA_RUEDA,
        f::ELEGIR_FILA_CON_TECLAS,
        f::NO_CORRER_DE_MAS,
    ],
},
Nodo {
    numero: logica::ARBOL,
    // Como la lista: dónde está el puntero y si el suceso es suyo; qué fila marca; soltar
    // (arrastrar) antes que apretar; el foco antes que tocar; el menú; la rueda; las teclas; y
    // al final, no correr de más.
    funciones: &[
        f::ENCIMA,
        f::TOMAR_ENCIMA,
        f::MARCAR_FILA,
        f::ARRASTRAR_NODO,
        f::ENFOCAR_CON_CLIC,
        f::TOCAR_NODO,
        f::MENU_DE_LA_FILA,
        f::CORRER_FILAS_CON_LA_RUEDA,
        f::ELEGIR_NODO_CON_TECLAS,
        f::NO_CORRER_DE_MAS,
    ],
},
Nodo {
    numero: logica::DIALOGO,
    // Abierto, todo es suyo; qué botón tiene el puntero; y elegir (o cerrar).
    funciones: &[f::TOMAR_TODO, f::MARCAR_BOTON, f::ELEGIR_BOTON],
},
Nodo {
    numero: logica::CAMPO,
    // Dónde está el puntero y si el suceso es suyo; el foco antes que el clic que deja el
    // cursor; las teclas; y al final, que el cursor se vea.
    funciones: &[f::ENCIMA, f::TOMAR_ENCIMA, f::ENFOCAR_CON_CLIC, f::SELECCIONAR_CON_EL_RATON, f::ESCRIBIR, f::AJUSTAR_LA_VISTA],
},
Nodo {
    numero: logica::PEDIR,
    // Lo del diálogo, con el ratón en su campo antes de elegir; las teclas que no son del
    // diálogo van al campo; y al final, que el cursor se vea.
    funciones: &[f::TOMAR_TODO, f::MARCAR_BOTON, f::SELECCIONAR_EN_EL_DIALOGO, f::ELEGIR_O_ESCRIBIR, f::AJUSTAR_EL_CAMPO_DEL_DIALOGO],
},
Nodo {
    numero: logica::DIVISOR,
    // Tomar la raya, llevarla y soltarla (y no achicar de más ninguna zona).
    funciones: &[f::ARRASTRAR_EL_DIVISOR],
},
Nodo {
    numero: logica::GLOBO,
    // Aparecer con el puntero quieto; no toma nada.
    funciones: &[f::MOSTRAR_AL_QUEDARSE_QUIETO],
},
Nodo {
    numero: logica::VISTA,
    // Dónde está el puntero; el foco con el clic; y pasarle a su contenido lo que es suyo.
    funciones: &[f::ENCIMA, f::ENFOCAR_CON_CLIC, f::PASAR_A_SU_CONTENIDO],
},
Nodo {
    numero: logica::ARCHIVOS,
    // Abierto, todo es de su contenido.
    funciones: &[f::PASAR_TODO_A_SU_CONTENIDO],
},
Nodo {
    numero: logica::LINEA,
    // Dónde está el puntero y si el suceso es suyo; el foco con el clic; y las teclas.
    funciones: &[f::ENCIMA, f::TOMAR_ENCIMA, f::ENFOCAR_CON_CLIC, f::ESCRIBIR_EN_LA_LINEA],
}];

/// El nodo de un número (`None` si no existe: lo dice el director al cargar).
pub fn nodo(numero: u8) -> Option<&'static Nodo> {
    NODOS.iter().find(|n| n.numero == numero)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::funciones::funcion;
    use rustgraph_catalogo::LOGICA;

    #[test]
    fn cada_nodo_del_catalogo_existe_y_sus_funciones_tambien() {
        for e in &LOGICA {
            let n = nodo(e.numero).unwrap_or_else(|| panic!("el nodo «{}» no está", e.nombre));
            assert!(!n.funciones.is_empty() && n.funciones.len() <= MAX_FUNCIONES, "«{}»", e.nombre);
            for &g in n.funciones {
                assert!(funcion(g).is_some(), "«{}» usa la función {g}, que no existe", e.nombre);
            }
        }
        for n in &NODOS {
            assert!(LOGICA.iter().any(|e| e.numero == n.numero), "el nodo {} no está en el catálogo", n.numero);
        }
    }
}
