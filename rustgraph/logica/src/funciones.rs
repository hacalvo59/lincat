//! Las funciones de la interfaz: un número del catálogo de Funciones, un proceso
//! (`rustgraph_catalogo::funcion`). **Todas con la misma firma** ([`Funcion`]): leen las
//! casillas del widget y lo que trajo el bus en la vuelta, y dejan su resultado en casillas.
//! No dibujan: las capas leen esas casillas (la regla de la lectura). No saben qué widget son
//! ni quién las llama: el nodo de lógica dice cuáles corren y en qué orden.

use crate::entrada::{Entrada, Suceso};
use crate::{arbol, campo, dialogo, divisor, globo, linea, lista, pedir, vista};
use crate::pestanas;
use crate::tensor::{c0, cn, estado, Dir, TensorWidget, ALTO_RAYA, NINGUNO, VIVO};
use motor::q64::Q64;
use rustgraph_catalogo::{aviso, capa, funcion as f, variante};
use rustgraph_teclado::codigo;

/// La firma de todas las funciones.
pub type Funcion = fn(&mut TensorWidget, &Entrada);

/// La función de un número del catálogo (`None` si no existe: lo dice el director al cargar).
pub fn funcion(numero: u8) -> Option<Funcion> {
    TABLA.iter().find(|(n, _)| *n == numero).map(|(_, g)| *g)
}

/// Número → función, en el orden del catálogo.
const TABLA: [(u8, Funcion); 61] = [
    (f::ENCIMA, encima),
    (f::CERCA, cerca),
    (f::TOMAR, tomar),
    (f::TOCAR, tocar),
    (f::ESCONDER_AL_TOCAR, esconder_al_tocar),
    (f::ESCONDER_CLIC_AFUERA, esconder_clic_afuera),
    (f::ESCONDER_CON_ESC, esconder_con_esc),
    (f::APARECER_CERCA, aparecer_cerca),
    (f::ESCONDER_LEJOS, esconder_lejos),
    (f::MARCAR_RENGLON, marcar_renglon),
    (f::RESALTAR_MARCADO, resaltar_marcado),
    (f::TOMAR_ENCIMA_O_FOCO, tomar_encima_o_foco),
    (f::PRESIONAR, presionar),
    (f::TOCAR_AL_SOLTAR, tocar_al_soltar),
    (f::TOCAR_CON_ENTER, tocar_con_enter),
    (f::TOMAR_ENCIMA, tomar_encima),
    (f::ALTERNAR, alternar),
    (f::DESLIZAR, deslizar),
    (f::TOMAR_CON_LISTA, tomar_con_lista),
    (f::ELEGIR_EN_LISTA, elegir_en_lista),
    (f::ABRIR_Y_CERRAR, abrir_y_cerrar),
    (f::ELEGIR_CON_FLECHAS, elegir_con_flechas),
    (f::ELEGIDO_ES_VALOR, elegido_es_valor),
    (f::MARCAR_EN_LISTA, marcar_en_lista),
    (f::DESPLAZAR, desplazar),
    (f::TOCAR_EN_ZONA, tocar_en_zona),
    (f::APARECER_EN_EL_PUNTERO, aparecer_en_el_puntero),
    (f::MARCAR_CON_FLECHAS, marcar_con_flechas),
    (f::TOCAR_MARCADO_CON_ENTER, tocar_marcado_con_enter),
    (f::MARCAR_PESTANA, pestanas::marcar_pestana),
    (f::TOCAR_PESTANA, pestanas::tocar_pestana),
    (f::CERRAR_CON_EL_MEDIO, pestanas::cerrar_con_el_medio),
    (f::MENU_DE_LA_PESTANA, pestanas::menu_de_la_pestana),
    (f::ARRASTRAR_PESTANA, pestanas::arrastrar_pestana),
    (f::CORRER_PESTANAS_CON_LA_RUEDA, pestanas::correr_pestanas_con_la_rueda),
    (f::TRAER_LA_ELEGIDA, pestanas::traer_la_elegida),
    (f::MARCAR_FILA, lista::marcar_fila),
    (f::ENFOCAR_CON_CLIC, lista::enfocar_con_clic),
    (f::ELEGIR_FILA, lista::elegir_fila),
    (f::MENU_DE_LA_FILA, lista::menu_de_la_fila),
    (f::CORRER_FILAS_CON_LA_RUEDA, lista::correr_filas_con_la_rueda),
    (f::ELEGIR_FILA_CON_TECLAS, lista::elegir_fila_con_teclas),
    (f::NO_CORRER_DE_MAS, lista::no_correr_de_mas),
    (f::TOCAR_NODO, arbol::tocar_nodo),
    (f::ARRASTRAR_NODO, arbol::arrastrar_nodo),
    (f::ELEGIR_NODO_CON_TECLAS, arbol::elegir_nodo_con_teclas),
    (f::TOMAR_TODO, dialogo::tomar_todo),
    (f::MARCAR_BOTON, dialogo::marcar_boton),
    (f::ELEGIR_BOTON, dialogo::elegir_boton),
    (f::ESCRIBIR, campo::escribir),
    (f::SELECCIONAR_CON_EL_RATON, campo::seleccionar_con_el_raton),
    (f::AJUSTAR_LA_VISTA, campo::ajustar_la_vista),
    (f::SELECCIONAR_EN_EL_DIALOGO, pedir::seleccionar_en_el_dialogo),
    (f::ELEGIR_O_ESCRIBIR, pedir::elegir_o_escribir),
    (f::AJUSTAR_EL_CAMPO_DEL_DIALOGO, pedir::ajustar_el_campo_del_dialogo),
    (f::ARRASTRAR_EL_DIVISOR, divisor::arrastrar_el_divisor),
    (f::MOSTRAR_AL_QUEDARSE_QUIETO, globo::mostrar_al_quedarse_quieto),
    (f::PASAR_A_SU_CONTENIDO, vista::pasar_a_su_contenido),
    (f::PASAR_TODO_A_SU_CONTENIDO, vista::pasar_todo_a_su_contenido),
    (f::ESCRIBIR_EN_LA_LINEA, linea::escribir_en_la_linea),
    (f::CORRER_LA_LISTA_CON_LA_RUEDA, correr_la_lista_con_la_rueda),
];

// ── Lo que comparten ──

/// ¿(x, y) está dentro de (rx, ry, ancho, alto)? (el borde derecho y el de abajo, afuera).
fn dentro(x: Q64, y: Q64, r: [Q64; 4]) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

/// El rectángulo del widget.
fn lugar(t: &TensorWidget) -> [Q64; 4] {
    t.rect(Dir::c0(c0::LUGAR_X))
}

/// Dónde están los renglones: en la lista (la zona de la capa Contenido) si tiene una, o en el
/// lugar del widget (la caja).
fn base_renglones(t: &TensorWidget) -> [Q64; 4] {
    let z = lista(t);
    if z[2] > Q64::CERO { z } else { lugar(t) }
}

/// La lista de la desplegable y del menú: la zona de su capa Contenido.
fn lista(t: &TensorWidget) -> [Q64; 4] {
    t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X))
}

/// Cuántas rayas hay hasta el renglón `n`, contando la suya (las rayas van arriba del renglón
/// que las lleva).
fn rayas_hasta(t: &TensorWidget, n: i64) -> i64 {
    if n < 0 {
        return 0;
    }
    let hasta = if n >= 127 { u128::MAX } else { (1u128 << (n + 1)) - 1 };
    (t.bits(c0::RAYAS) & hasta).count_ones() as i64
}

/// El rectángulo del renglón `n`: dentro de su base, debajo del título (si lleva), con el
/// margen, corrido por las rayas que tiene arriba.
fn rect_renglon(t: &TensorWidget, n: i64) -> [Q64; 4] {
    let [x, y, w, _] = base_renglones(t);
    let m = t.leer(Dir::c0(c0::MARGEN));
    let alto = t.leer(Dir::c0(c0::ALTO_RENGLON));
    let arriba = Q64::de_entero(t.entero(c0::ARRIBA));
    let rayas = Q64::de_entero(ALTO_RAYA * rayas_hasta(t, n));
    // Corrida (la lista de una desplegable con más opciones de las que entran): sube lo que se
    // corrió.
    let n = n - corrida(t);
    [x + m, y + arriba + m + Q64(alto.0 * n as i128) + rayas, w - m - m, alto]
}

/// Desde qué renglón se ve la lista abierta (0 si entran todos; desde la versión 20).
pub(crate) fn corrida(t: &TensorWidget) -> i64 {
    t.entero_cn(cn::DESDE).max(0)
}

/// Cuántos renglones entran en la lista abierta (al menos uno).
pub(crate) fn entran_en_la_lista(t: &TensorWidget) -> i64 {
    let alto = t.leer(Dir::c0(c0::ALTO_RENGLON)).piso().max(1);
    let m = t.leer(Dir::c0(c0::MARGEN)).piso();
    ((lista(t)[3].piso() - 2 * m) / alto).max(1)
}

/// Que el renglón `k` se vea en la lista abierta: si está arriba, sube; si está abajo, baja lo
/// justo. Y nunca se corre de más (la última queda abajo de todo).
pub(crate) fn traer_a_la_lista(t: &mut TensorWidget, k: i64) {
    let (n, v) = (t.entero(c0::RENGLONES).max(0), entran_en_la_lista(t));
    let mut d = corrida(t);
    if k >= 0 && k < d {
        d = k;
    } else if k >= d + v {
        d = k + 1 - v;
    }
    t.poner_entero_cn(cn::DESDE, d.clamp(0, (n - v).max(0)));
}

/// El renglón bajo (x, y), o [`NINGUNO`]. Una división entera de los crudos: exacta.
fn renglon_en(t: &TensorWidget, x: Q64, y: Q64) -> i64 {
    let n = t.entero(c0::RENGLONES);
    let alto = t.leer(Dir::c0(c0::ALTO_RENGLON));
    if n <= 0 || alto <= Q64::CERO {
        return NINGUNO;
    }
    if t.bits(c0::RAYAS) != 0 {
        // Con rayas los renglones no son parejos: se busca de a uno (a lo sumo 128).
        return (0..n).find(|&k| dentro(x, y, rect_renglon(t, k))).unwrap_or(NINGUNO);
    }
    let primero = rect_renglon(t, 0);
    let todos = [primero[0], primero[1], primero[2], Q64(alto.0 * n as i128)];
    if !dentro(x, y, todos) {
        return NINGUNO;
    }
    ((y - primero[1]).0 / alto.0) as i64
}

fn esta(t: &TensorWidget, bit: u128) -> bool {
    t.bits(c0::ESTADO) & bit != 0
}

/// Se esconde: deja de estar vivo y olvida lo marcado.
fn esconder(t: &mut TensorWidget) {
    t.con_bits(c0::ACTIVAS, VIVO, false);
    t.poner_entero(c0::MARCADO, NINGUNO);
}

// ── Las funciones ──

/// `ENCIMA`: el puntero sobre el lugar del widget (solo con sucesos del ratón).
fn encima(t: &mut TensorWidget, e: &Entrada) {
    if e.suceso.de_raton() {
        let si = dentro(e.x, e.y, lugar(t));
        t.con_bits(c0::ESTADO, estado::ENCIMA, si);
    }
}

/// `CERCA`: el puntero en la zona que lo llama (solo con sucesos del ratón).
fn cerca(t: &mut TensorWidget, e: &Entrada) {
    if e.suceso.de_raton() {
        let si = dentro(e.x, e.y, t.rect(Dir::c0(c0::LLAMADA_X)));
        t.con_bits(c0::ESTADO, estado::CERCA, si);
    }
}

/// `TOMAR`: el suceso es para el widget si está a la vista y es del ratón sobre él, o es Esc.
fn tomar(t: &mut TensorWidget, e: &Entrada) {
    let si = t.visible() && ((e.suceso.de_raton() && esta(t, estado::ENCIMA)) || e.suceso == Suceso::Tecla(codigo::ESC));
    t.con_bits(c0::ESTADO, estado::TOMADO, si);
}

/// `TOCAR`: un clic sobre un renglón habilitado lo elige y avisa «tocado».
fn tocar(t: &mut TensorWidget, e: &Entrada) {
    if !(t.visible() && e.suceso == Suceso::Clic && esta(t, estado::ENCIMA)) {
        return;
    }
    let n = renglon_en(t, e.x, e.y);
    if t.habilitado(n) {
        t.poner_entero(c0::ELEGIDO, n);
        t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
    }
}

/// `ESCONDER_AL_TOCAR`: con el aviso «tocado» puesto, se esconde.
fn esconder_al_tocar(t: &mut TensorWidget, _e: &Entrada) {
    if t.visible() && t.bits(c0::AVISO) & (1 << aviso::TOCADO) != 0 {
        esconder(t);
    }
}

/// `ESCONDER_CLIC_AFUERA`: un clic fuera del widget lo esconde.
fn esconder_clic_afuera(t: &mut TensorWidget, e: &Entrada) {
    if t.visible() && e.suceso == Suceso::Clic && !esta(t, estado::ENCIMA) {
        esconder(t);
    }
}

/// `ESCONDER_CON_ESC`: Esc lo esconde.
fn esconder_con_esc(t: &mut TensorWidget, e: &Entrada) {
    if t.visible() && e.suceso == Suceso::Tecla(codigo::ESC) {
        esconder(t);
    }
}

/// `APARECER_CERCA`: escondido, aparece cuando el puntero llega a la zona que lo llama.
fn aparecer_cerca(t: &mut TensorWidget, e: &Entrada) {
    if !t.visible() && e.suceso == Suceso::Movio && esta(t, estado::CERCA) {
        t.con_bits(c0::ACTIVAS, VIVO, true);
        t.poner_entero(c0::MARCADO, NINGUNO);
    }
}

/// `ESCONDER_LEJOS`: a la vista, se esconde cuando el puntero sale de él y de la zona.
fn esconder_lejos(t: &mut TensorWidget, e: &Entrada) {
    if t.visible() && e.suceso == Suceso::Movio && !esta(t, estado::ENCIMA) && !esta(t, estado::CERCA) {
        esconder(t);
    }
}

/// `MARCAR_RENGLON`: con el puntero encima, marca el renglón que está debajo.
fn marcar_renglon(t: &mut TensorWidget, e: &Entrada) {
    if t.visible() && e.suceso == Suceso::Movio && esta(t, estado::ENCIMA) {
        let n = renglon_en(t, e.x, e.y);
        t.poner_entero(c0::MARCADO, n);
    }
}

/// `RESALTAR_MARCADO`: escribe en la capa Resaltado la zona del renglón marcado (si está habilitado), o la borra
/// (ancho cero). No toca el «ojo» de la capa: ese es del tema (el de CNC la apaga y la lógica no
/// la vuelve a prender).
fn resaltar_marcado(t: &mut TensorWidget, _e: &Entrada) {
    let n = t.entero(c0::MARCADO);
    let r = if t.visible() && t.habilitado(n) { rect_renglon(t, n) } else { [Q64::CERO; 4] };
    t.poner_rect(Dir::nueva(capa::RESALTADO, cn::ZONA_X), r);
}

/// `TOMAR_ENCIMA_O_FOCO`: el suceso es para el widget si está a la vista y es del ratón sobre
/// él, o es Enter y tiene el foco. (No toma Esc: un botón siempre a la vista se lo quitaría a la
/// app.)
fn tomar_encima_o_foco(t: &mut TensorWidget, e: &Entrada) {
    let si = t.visible() && ((e.suceso.de_raton() && esta(t, estado::ENCIMA)) || (e.suceso == Suceso::Tecla(codigo::ENTER) && esta(t, estado::FOCO)));
    t.con_bits(c0::ESTADO, estado::TOMADO, si);
}

/// `PRESIONAR`: un clic encima lo hunde; al soltar, en cualquier lado, se levanta (así nunca
/// queda hundido si se suelta afuera).
fn presionar(t: &mut TensorWidget, e: &Entrada) {
    match e.suceso {
        Suceso::Clic if t.visible() && esta(t, estado::ENCIMA) && !esta(t, estado::APAGADO) => t.con_bits(c0::ESTADO, estado::PRESIONADO, true),
        Suceso::Suelto => t.con_bits(c0::ESTADO, estado::PRESIONADO, false),
        _ => {}
    }
}

/// `TOCAR_AL_SOLTAR`: soltar encima de lo que estaba hundido avisa «tocado». Si se suelta
/// afuera, no: así se puede arrepentir corriendo el puntero antes de soltar. Apagado, nunca.
fn tocar_al_soltar(t: &mut TensorWidget, e: &Entrada) {
    if t.visible() && e.suceso == Suceso::Suelto && esta(t, estado::PRESIONADO) && esta(t, estado::ENCIMA) && !esta(t, estado::APAGADO) {
        t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
    }
}

/// `TOCAR_CON_ENTER`: con el foco, Enter avisa «tocado».
fn tocar_con_enter(t: &mut TensorWidget, e: &Entrada) {
    if t.visible() && e.suceso == Suceso::Tecla(codigo::ENTER) && esta(t, estado::FOCO) && !esta(t, estado::APAGADO) {
        t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
    }
}

/// ¿El puntero está sobre la lista abierta?
fn sobre_lista(t: &TensorWidget, e: &Entrada) -> bool {
    esta(t, estado::ABIERTO) && dentro(e.x, e.y, lista(t))
}

/// Abre la lista con la elegida a la vista (si no entran todas, se corre hasta ella).
fn abrir(t: &mut TensorWidget) {
    t.con_bits(c0::ESTADO, estado::ABIERTO, true);
    let k = t.entero(c0::ELEGIDO);
    traer_a_la_lista(t, k);
}

/// `CORRER_LA_LISTA_CON_LA_RUEDA`: con la lista abierta y el puntero encima de ella, la rueda
/// corre sus renglones de a tres, sin pasarse.
fn correr_la_lista_con_la_rueda(t: &mut TensorWidget, e: &Entrada) {
    if let Suceso::Rueda(d) = e.suceso {
        if t.visible() && sobre_lista(t, e) {
            let max = (t.entero(c0::RENGLONES).max(0) - entran_en_la_lista(t)).max(0);
            t.poner_entero_cn(cn::DESDE, (corrida(t) - 3 * d as i64).clamp(0, max));
            t.con_bits(c0::ESTADO, estado::TOMADO, true);
        }
    }
}

/// Cierra la lista y olvida lo marcado.
fn cerrar(t: &mut TensorWidget) {
    t.con_bits(c0::ESTADO, estado::ABIERTO, false);
    t.poner_entero(c0::MARCADO, NINGUNO);
}

/// `TOMAR_CON_LISTA`: el suceso es para el widget si está a la vista y es del ratón sobre él o
/// sobre su lista abierta. Las teclas las toma la función que las usa.
fn tomar_con_lista(t: &mut TensorWidget, e: &Entrada) {
    let si = t.visible() && e.suceso.de_raton() && (esta(t, estado::ENCIMA) || sobre_lista(t, e));
    t.con_bits(c0::ESTADO, estado::TOMADO, si);
}

/// `ELEGIR_EN_LISTA`: un clic sobre un renglón habilitado de la lista abierta lo elige, avisa
/// «tocado» y la cierra. Sobre uno apagado, no hace nada (la lista sigue abierta).
fn elegir_en_lista(t: &mut TensorWidget, e: &Entrada) {
    if !(t.visible() && e.suceso == Suceso::Clic && sobre_lista(t, e)) {
        return;
    }
    let n = renglon_en(t, e.x, e.y);
    if t.habilitado(n) {
        t.poner_entero(c0::ELEGIDO, n);
        t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
        cerrar(t);
    }
}

/// `ABRIR_Y_CERRAR`: un clic encima, o Enter con el foco, abre o cierra la lista; un clic fuera
/// del widget y de la lista, o Esc, la cierran. Enter y Esc los toma.
fn abrir_y_cerrar(t: &mut TensorWidget, e: &Entrada) {
    if !t.visible() {
        return;
    }
    let abierta = esta(t, estado::ABIERTO);
    match e.suceso {
        Suceso::Clic if esta(t, estado::ENCIMA) => {
            if abierta { cerrar(t) } else { abrir(t) }
        }
        Suceso::Clic if abierta && !sobre_lista(t, e) => cerrar(t),
        Suceso::Tecla(codigo::ENTER) if esta(t, estado::FOCO) => {
            if abierta { cerrar(t) } else { abrir(t) }
            t.con_bits(c0::ESTADO, estado::TOMADO, true);
        }
        Suceso::Tecla(codigo::ESC) if abierta => {
            cerrar(t);
            t.con_bits(c0::ESTADO, estado::TOMADO, true);
        }
        _ => {}
    }
}

/// `ELEGIR_CON_FLECHAS`: con el foco, la flecha de abajo elige el renglón siguiente y la de
/// arriba el anterior (sin pasar del primero ni del último) y avisa «tocado». Las toma.
fn elegir_con_flechas(t: &mut TensorWidget, e: &Entrada) {
    if !(t.visible() && esta(t, estado::FOCO)) {
        return;
    }
    let paso = match e.suceso {
        Suceso::Tecla(codigo::ABAJO) => 1,
        Suceso::Tecla(codigo::ARRIBA) => -1,
        _ => return,
    };
    let ultimo = t.entero(c0::RENGLONES) - 1;
    let n = (t.entero(c0::ELEGIDO) + paso).clamp(0, ultimo.max(0));
    if n != t.entero(c0::ELEGIDO) && t.habilitado(n) {
        t.poner_entero(c0::ELEGIDO, n);
        t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
    }
    t.con_bits(c0::ESTADO, estado::TOMADO, true);
}

/// `ELEGIDO_ES_VALOR`: si se eligió un renglón, ese número pasa a ser el valor; en lugar de
/// «tocado» avisa «cambiado» (y solo si cambió).
fn elegido_es_valor(t: &mut TensorWidget, _e: &Entrada) {
    if t.bits(c0::AVISO) & (1 << aviso::TOCADO) != 0 {
        t.con_bits(c0::AVISO, 1 << aviso::TOCADO, false);
        cambiar_valor(t, Q64::de_entero(t.entero(c0::ELEGIDO)));
    }
}

/// `MARCAR_EN_LISTA`: con la lista abierta, marca el renglón que está bajo el puntero (ninguno
/// si está afuera).
fn marcar_en_lista(t: &mut TensorWidget, e: &Entrada) {
    if t.visible() && e.suceso == Suceso::Movio && esta(t, estado::ABIERTO) {
        let n = if sobre_lista(t, e) { renglon_en(t, e.x, e.y) } else { NINGUNO };
        t.poner_entero(c0::MARCADO, n);
    }
}

/// Cuánto corre el desplazable cada flecha, en píxeles.
pub const PASO_DESPLAZAR: i64 = 20;

/// `DESPLAZAR`: con el puntero encima, la flecha de abajo corre el contenido
/// [`PASO_DESPLAZAR`] píxeles y la de arriba lo vuelve, sin salir del rango (de 0 a lo que se
/// puede correr). Avisa «cambiado» y toma la flecha.
fn desplazar(t: &mut TensorWidget, e: &Entrada) {
    if !(t.visible() && esta(t, estado::ENCIMA)) {
        return;
    }
    let (min, max) = t.rango();
    let paso = Q64::de_entero(PASO_DESPLAZAR);
    let nuevo = match e.suceso {
        Suceso::Tecla(codigo::ABAJO) => (t.valor() + paso).min(max),
        Suceso::Tecla(codigo::ARRIBA) => (t.valor() - paso).max(min),
        _ => return,
    };
    cambiar_valor(t, nuevo);
    t.con_bits(c0::ESTADO, estado::TOMADO, true);
}

/// `TOCAR_EN_ZONA`: un clic sobre la zona de la capa Contenido (el botón de cerrar de la
/// ventana) avisa «tocado».
fn tocar_en_zona(t: &mut TensorWidget, e: &Entrada) {
    if t.visible() && e.suceso == Suceso::Clic && dentro(e.x, e.y, lista(t)) {
        t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
    }
}

/// `APARECER_EN_EL_PUNTERO`: un clic derecho en la zona que lo llama (y no sobre él mismo, si
/// ya está a la vista) lo muestra con la esquina de arriba a la izquierda en el puntero, sin
/// salirse de esa zona: si no entra a la derecha se corre a la izquierda, y si no entra abajo,
/// se abre hacia arriba. Toma el clic. Apagado (sin su condición) o sin ninguna orden que se
/// vea, no aparece; y si estaba a la vista cuando se apagó, se esconde (otro menú de la misma
/// zona es el que sirve ahora).
fn aparecer_en_el_puntero(t: &mut TensorWidget, e: &Entrada) {
    if esta(t, estado::APAGADO) || t.entero(c0::RENGLONES) <= 0 {
        if t.visible() {
            esconder(t);
        }
        return;
    }
    let zona = t.rect(Dir::c0(c0::LLAMADA_X));
    if e.suceso != Suceso::ClicDerecho || !dentro(e.x, e.y, zona) || (t.visible() && esta(t, estado::ENCIMA)) {
        return;
    }
    let [_, _, w, h] = lugar(t);
    let (derecha, pie) = (zona[0] + zona[2], zona[1] + zona[3]);
    let x = e.x.min(derecha - w).max(zona[0]);
    let y = if e.y + h > pie { (e.y - h).max(zona[1]) } else { e.y };
    t.poner_rect(Dir::c0(c0::LUGAR_X), [x, y, w, h]);
    t.con_bits(c0::ACTIVAS, VIVO, true);
    t.poner_entero(c0::MARCADO, NINGUNO);
    let encima = dentro(e.x, e.y, lugar(t));
    t.con_bits(c0::ESTADO, estado::ENCIMA, encima);
    t.con_bits(c0::ESTADO, estado::TOMADO, true);
}

/// ¿Sus renglones se ven? A la vista y, si tiene lista (la zona de su capa Contenido), con la
/// lista abierta. (El menú contextual no tiene lista: sus renglones son él mismo.)
fn renglones_a_la_vista(t: &TensorWidget) -> bool {
    t.visible() && (lista(t)[2] == Q64::CERO || esta(t, estado::ABIERTO))
}

/// `MARCAR_CON_FLECHAS`: con sus renglones a la vista, la flecha de abajo marca el renglón
/// habilitado que sigue y la de arriba el anterior, dando la vuelta y salteando los apagados.
/// Sin nada marcado (o con uno apagado), abajo marca el primero y arriba el último. Las toma.
fn marcar_con_flechas(t: &mut TensorWidget, e: &Entrada) {
    if !renglones_a_la_vista(t) {
        return;
    }
    let baja = match e.suceso {
        Suceso::Tecla(codigo::ABAJO) => true,
        Suceso::Tecla(codigo::ARRIBA) => false,
        _ => return,
    };
    let n = t.entero(c0::RENGLONES);
    let m = t.entero(c0::MARCADO);
    let desde = if t.habilitado(m) { m } else if baja { n - 1 } else { 0 };
    if n > 0 {
        let siguiente = (1..=n).map(|d| if baja { (desde + d) % n } else { (desde + 2 * n - d) % n }).find(|&k| t.habilitado(k));
        t.poner_entero(c0::MARCADO, siguiente.unwrap_or(NINGUNO));
    }
    t.con_bits(c0::ESTADO, estado::TOMADO, true);
}

/// `TOCAR_MARCADO_CON_ENTER`: con sus renglones a la vista, Enter elige el renglón marcado (si
/// está habilitado) y avisa «tocado»; si tiene lista, la cierra (aunque no haya nada marcado).
/// Lo toma.
fn tocar_marcado_con_enter(t: &mut TensorWidget, e: &Entrada) {
    if !(renglones_a_la_vista(t) && matches!(e.suceso, Suceso::Tecla(codigo::ENTER | codigo::KP_ENTER))) {
        return;
    }
    let m = t.entero(c0::MARCADO);
    if t.habilitado(m) {
        t.poner_entero(c0::ELEGIDO, m);
        t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
    }
    if lista(t)[2] > Q64::CERO {
        cerrar(t);
    }
    t.con_bits(c0::ESTADO, estado::TOMADO, true);
}

/// `TOMAR_ENCIMA`: el suceso es para el widget si está a la vista y es del ratón sobre él. Las
/// teclas no: las toma la función que las usa (así una tecla que el widget no usa le llega a la
/// app).
fn tomar_encima(t: &mut TensorWidget, e: &Entrada) {
    let si = t.visible() && e.suceso.de_raton() && esta(t, estado::ENCIMA);
    t.con_bits(c0::ESTADO, estado::TOMADO, si);
}

/// Pone el valor y, si cambió, avisa «cambiado».
fn cambiar_valor(t: &mut TensorWidget, v: Q64) {
    if v != t.valor() && t.poner_valor(v) {
        t.con_bits(c0::AVISO, 1 << aviso::CAMBIADO, true);
    }
}

/// `ALTERNAR`: un clic encima, o Espacio con el foco, da vuelta el valor (el mínimo ↔ el
/// máximo: en la casilla, 0 ↔ 1) y avisa «cambiado». Espacio lo toma.
fn alternar(t: &mut TensorWidget, e: &Entrada) {
    if !t.visible() {
        return;
    }
    let clic = e.suceso == Suceso::Clic && esta(t, estado::ENCIMA);
    let espacio = e.suceso == Suceso::Tecla(codigo::ESPACIO) && esta(t, estado::FOCO);
    if clic || espacio {
        let (min, max) = t.rango();
        cambiar_valor(t, if t.valor() == max { min } else { max });
    }
    if espacio {
        t.con_bits(c0::ESTADO, estado::TOMADO, true);
    }
}

/// `DESLIZAR`: el riel es la zona de la capa Contenido (en el fader, parado: abajo el mínimo). Un clic encima, o mover lo hundido
/// (arrastrar, aunque el puntero salga), pone el valor donde está el puntero:
/// `mín + ⌊rango · (x − riel) / ancho del riel⌋`, siempre adentro del rango. Las flechas con el
/// foco lo mueven un décimo del rango (al menos 1). Va de a enteros. Avisa «cambiado»; mientras
/// arrastra y con las flechas, el suceso es suyo.
fn deslizar(t: &mut TensorWidget, e: &Entrada) {
    if !t.visible() {
        return;
    }
    let (min, max) = t.rango();
    let rango = max - min;
    let hundido = esta(t, estado::PRESIONADO);
    if (e.suceso == Suceso::Clic && esta(t, estado::ENCIMA)) || (e.suceso == Suceso::Movio && hundido) {
        let [x, y, w, h] = t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X));
        if t.variante(capa::CONTENIDO) == variante::FADER {
            // El fader, parado: abajo el mínimo, arriba el máximo.
            if h > Q64::CERO {
                let rel = (y + h - e.y).clamp(Q64::CERO, h);
                cambiar_valor(t, min + Q64::de_entero(rango.mul_div(rel, h).piso()));
            }
        } else if w > Q64::CERO {
            let rel = (e.x - x).clamp(Q64::CERO, w);
            cambiar_valor(t, min + Q64::de_entero(rango.mul_div(rel, w).piso()));
        }
        if hundido {
            t.con_bits(c0::ESTADO, estado::TOMADO, true);
        }
        return;
    }
    if !esta(t, estado::FOCO) {
        return;
    }
    let paso = Q64::de_entero(rango.div_entero(10).piso().max(1));
    let v = t.valor();
    let nuevo = match e.suceso {
        Suceso::Tecla(codigo::DERECHA | codigo::ARRIBA) => (v + paso).min(max),
        Suceso::Tecla(codigo::IZQUIERDA | codigo::ABAJO) => (v - paso).max(min),
        _ => return,
    };
    cambiar_valor(t, nuevo);
    t.con_bits(c0::ESTADO, estado::TOMADO, true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_catalogo::FUNCIONES;

    #[test]
    fn cada_numero_del_catalogo_tiene_su_funcion_y_al_reves() {
        for e in &FUNCIONES {
            assert!(funcion(e.numero).is_some(), "«{}» no tiene función", e.nombre);
        }
        for (n, _) in &TABLA {
            assert!(FUNCIONES.iter().any(|e| e.numero == *n), "la función {n} no está en el catálogo");
        }
        assert!(funcion(0).is_none());
    }

    /// La caja del borde de `rustgraph-interfaz` con las mismas medidas: un panel de
    /// 1000 × 200 en (0, 500), la franja de 24 a la derecha y 3 renglones de 28 con margen 6.
    fn caja() -> TensorWidget {
        let mut t = TensorWidget::nuevo();
        let q = Q64::de_entero;
        t.poner_rect(Dir::c0(c0::LUGAR_X), [q(812), q(508), q(180), q(96)]);
        t.poner_rect(Dir::c0(c0::LLAMADA_X), [q(976), q(500), q(24), q(200)]);
        t.poner_entero(c0::RENGLONES, 3);
        assert!(t.escribir(Dir::c0(c0::ALTO_RENGLON), q(28)));
        assert!(t.escribir(Dir::c0(c0::MARGEN), q(6)));
        t.poner_bits(c0::HABILITADOS, 0b101);
        t
    }

    /// Una vuelta: el director borra el aviso al empezar y corre el nodo de la caja.
    fn vuelta(t: &mut TensorWidget, x: i64, y: i64, s: Suceso) -> bool {
        t.poner_bits(c0::AVISO, 0);
        let e = Entrada::en(x, y, s);
        for &n in crate::nodos::nodo(rustgraph_catalogo::logica::CAJA).unwrap().funciones {
            funcion(n).unwrap()(t, &e);
        }
        t.bits(c0::ESTADO) & estado::TOMADO != 0
    }

    fn tocado(t: &TensorWidget) -> Option<i64> {
        (t.bits(c0::AVISO) & (1 << aviso::TOCADO) != 0).then(|| t.entero(c0::ELEGIDO))
    }

    /// El centro del renglón `n`.
    fn centro(n: i64) -> (i64, i64) {
        (812 + 90, 508 + 6 + 28 * n + 14)
    }

    #[test]
    fn la_caja_del_borde_hecha_con_funciones() {
        let mut t = caja();
        // Lejos del borde: nada.
        assert!(!vuelta(&mut t, 500, 600, Suceso::Movio));
        assert!(!t.visible());
        // En el borde derecho aparece.
        vuelta(&mut t, 990, 600, Suceso::Movio);
        assert!(t.visible());
        assert_eq!(t.entero(c0::MARCADO), NINGUNO);
        // Recorrerla marca el renglón bajo el puntero y lo resalta.
        let (x, y) = centro(0);
        assert!(vuelta(&mut t, x, y, Suceso::Movio), "sobre la caja, el suceso es suyo");
        assert_eq!(t.entero(c0::MARCADO), 0);
        let q = Q64::de_entero;
        let ancho_resaltado = |t: &TensorWidget| t.rect(Dir::nueva(capa::RESALTADO, cn::ZONA_X))[2];
        assert_eq!(t.rect(Dir::nueva(capa::RESALTADO, cn::ZONA_X)), [q(818), q(514), q(168), q(28)]);
        // El apagado no se resalta ni se elige, pero el clic es de la caja.
        let (x, y) = centro(1);
        vuelta(&mut t, x, y, Suceso::Movio);
        assert_eq!(ancho_resaltado(&t), Q64::CERO, "el apagado no se resalta");
        assert!(vuelta(&mut t, x, y, Suceso::Clic));
        assert_eq!(tocado(&t), None);
        assert!(t.visible());
        // El habilitado se elige, avisa «tocado» y se esconde.
        let (x, y) = centro(2);
        assert!(vuelta(&mut t, x, y, Suceso::Clic));
        assert_eq!(tocado(&t), Some(2));
        assert!(!t.visible() && ancho_resaltado(&t) == Q64::CERO);
        // El aviso dura una vuelta.
        vuelta(&mut t, x, y, Suceso::Nada);
        assert_eq!(tocado(&t), None);
        // Al salir de la caja (y del borde) se esconde sola; en el borde sigue.
        vuelta(&mut t, 995, 690, Suceso::Movio);
        assert!(t.visible());
        vuelta(&mut t, 300, 600, Suceso::Movio);
        assert!(!t.visible());
    }

    #[test]
    fn esc_y_clic_afuera_la_esconden() {
        let mut t = caja();
        vuelta(&mut t, 990, 600, Suceso::Movio);
        assert!(vuelta(&mut t, 990, 600, Suceso::Tecla(codigo::ESC)), "Esc es de la caja");
        assert!(!t.visible());
        assert!(!vuelta(&mut t, 990, 600, Suceso::Tecla(codigo::ESC)), "escondida, Esc no es suyo");
        vuelta(&mut t, 990, 600, Suceso::Movio);
        assert!(!vuelta(&mut t, 100, 100, Suceso::Clic), "el clic afuera sigue para los demás");
        assert!(!t.visible());
    }

    #[test]
    fn mismo_mapa_mismo_resultado() {
        let pasos = [(990, 600, Suceso::Movio), (902, 528, Suceso::Movio), (902, 584, Suceso::Clic), (995, 690, Suceso::Movio)];
        let (mut a, mut b) = (caja(), caja());
        for (x, y, s) in pasos {
            vuelta(&mut a, x, y, s);
            vuelta(&mut b, x, y, s);
        }
        assert_eq!(a, b, "las mismas entradas dan el mismo tensor, casilla por casilla");
    }
}
