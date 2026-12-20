//! La barra de menús de una app, del catálogo (`barra` y un `titulo` por menú), armada en tiempo
//! de compilación desde su lista de menús de siempre (`&[Menu]`, la misma que puede usar un
//! lanzador de órdenes): cada menú es un título y cada ítem una orden, con su atajo y su raya.
//! Así lo que se ve en la barra y lo que ofrece el lanzador no pueden ser distintos.
//!
//! - La función de cada orden lleva el nombre de su texto ([`funciones_de`]); [`ordenes_de`]
//!   dice qué número de la app es cada una.
//! - Las que dependen de algo lo dicen con una tabla (orden, condición): [`relaciones_de`] la
//!   pone en la tabla de Relaciones y el director lo revisa en cada vuelta.
//!
//! ```ignore
//! const _: () = assert!(cada_texto_una_orden(MENUS));
//! const FILAS: usize = filas_de(MENUS);
//! const ORDENES: usize = cuantas_ordenes(MENUS);
//! const SI: [(u16, &str); 1] = [(id::ENVIAR_RED, "hay_red")];
//! static BARRA: Relaciones<FILAS, ORDENES> = relaciones_de(MENUS, &SI);
//! const FUNCIONES: [&str; ORDENES] = funciones_de(MENUS);
//! const ORDEN: [u16; ORDENES] = ordenes_de(MENUS);
//! let barra = BarraDeMenus::nueva(&BARRA, &FUNCIONES, &ORDEN, &["hay_red"], &SI, lugar, alto)?;
//! ```

use crate::menu::{Menu, ALTO_BARRA};
use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::widget;
use rustgraph_logica::tensor::{c0, estado, Dir};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, ErrorCarga, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_teclado::Teclado;

/// Cuántas filas lleva la tabla: la barra y un título por menú.
pub const fn filas_de(menus: &[Menu]) -> usize {
    1 + menus.len()
}

/// Cuántas órdenes hay en todos los menús.
pub const fn cuantas_ordenes(menus: &[Menu]) -> usize {
    let (mut n, mut i) = (0, 0);
    while i < menus.len() {
        n += menus[i].items.len();
        i += 1;
    }
    n
}

/// ¿Cada texto lleva a una sola orden? Hace falta: la función de cada orden lleva el nombre de
/// su texto, y dos órdenes distintas con el mismo texto irían a la misma. (La misma orden en
/// dos menús, con el mismo texto, sí puede.) Las apps lo revisan al compilar:
/// `const _: () = assert!(cada_texto_una_orden(MENUS));`.
pub const fn cada_texto_una_orden(menus: &[Menu]) -> bool {
    let mut i = 0;
    while i < menus.len() {
        let mut k = 0;
        while k < menus[i].items.len() {
            let a = menus[i].items[k].texto.as_bytes();
            // Contra todas las que siguen.
            let (mut j, mut l) = (i, k + 1);
            while j < menus.len() {
                while l < menus[j].items.len() {
                    if menus[j].items[l].id != menus[i].items[k].id && iguales(a, menus[j].items[l].texto.as_bytes()) {
                        return false;
                    }
                    l += 1;
                }
                j += 1;
                l = 0;
            }
            k += 1;
        }
        i += 1;
    }
    true
}

const fn iguales(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// La condición que habilita la orden `orden`, según la tabla `si` ("" = siempre).
pub const fn condicion_de(orden: u16, si: &[(u16, &'static str)]) -> &'static str {
    let mut i = 0;
    while i < si.len() {
        if si[i].0 == orden {
            return si[i].1;
        }
        i += 1;
    }
    ""
}

/// La tabla de la barra: la barra (de [`ALTO_BARRA`] de alto) y, adentro, un título por menú con
/// sus órdenes. `si`: las órdenes que dependen de una condición.
pub const fn relaciones_de<const R: usize, const O: usize>(menus: &'static [Menu], si: &[(u16, &'static str)]) -> Relaciones<R, O> {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::BARRA, "", Lugar::En([Q64::CERO, Q64::CERO, Q64(1280 << 64), Q64((ALTO_BARRA as i128) << 64)]), ""));
    let dentro = Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO };
    let mut i = 0;
    while i < menus.len() {
        declarar(r.agregar(widget::TITULO, menus[i].titulo, dentro, ""));
        let mut k = 0;
        while k < menus[i].items.len() {
            let it = &menus[i].items[k];
            let o = Opcion::nueva(it.texto, it.texto).atajo(it.atajo).si(condicion_de(it.id, si));
            declarar(r.opcion(if it.separador { o.raya() } else { o }));
            k += 1;
        }
        i += 1;
    }
    r
}

/// El nombre de la función de cada orden (su texto), en el orden de la tabla.
pub const fn funciones_de<const O: usize>(menus: &'static [Menu]) -> [&'static str; O] {
    let mut f = [""; O];
    let (mut n, mut i) = (0, 0);
    while i < menus.len() {
        let mut k = 0;
        while k < menus[i].items.len() {
            f[n] = menus[i].items[k].texto;
            n += 1;
            k += 1;
        }
        i += 1;
    }
    f
}

/// El número de la app de cada orden, en el orden de la tabla.
pub const fn ordenes_de<const O: usize>(menus: &'static [Menu]) -> [u16; O] {
    let mut o = [0; O];
    let (mut n, mut i) = (0, 0);
    while i < menus.len() {
        let mut k = 0;
        while k < menus[i].items.len() {
            o[n] = menus[i].items[k].id;
            n += 1;
            k += 1;
        }
        i += 1;
    }
    o
}

/// La barra de menús de una app: el director con sus tensores y lo que vale cada condición.
pub struct BarraDeMenus<const R: usize, const O: usize> {
    d: Director<'static, [TensorWidget; R], R, O>,
    orden: &'static [u16],
    condiciones: &'static [&'static str],
    si: &'static [(u16, &'static str)],
    valores: u128,
}

impl<const R: usize, const O: usize> BarraDeMenus<R, O> {
    /// Carga la tabla con la barra en `lugar`, en una pantalla de `alto` (hasta donde pueden
    /// bajar las listas). `funciones` y `orden`: los de [`funciones_de`] y [`ordenes_de`];
    /// `condiciones`: los nombres (bit n = la condición n); `si`: la tabla de [`relaciones_de`].
    /// Si no carga, o la barra no entra en `lugar`, lo dice.
    pub fn nueva(rel: &'static Relaciones<R, O>, funciones: &'static [&'static str], orden: &'static [u16], condiciones: &'static [&'static str], si: &'static [(u16, &'static str)], lugar: Rect, alto: u32) -> Result<Self, ErrorCarga> {
        let q = |v: i64| Q64::de_entero(v);
        let ancho = lugar.x as i64 + lugar.w as i64;
        let app = Aplicacion { funciones, condiciones, textos: &[], paneles: &[], pantalla: [q(ancho.max(1280)), q(alto as i64)] };
        let mut d = Director::cargar(rel, &app, core::array::from_fn(|_| TensorWidget::nuevo()))?;
        d.poner_lugar(0, [q(lugar.x as i64), q(lugar.y as i64), q(lugar.w as i64), q(lugar.h as i64)])?;
        Ok(BarraDeMenus { d, orden, condiciones, si, valores: 0 })
    }

    /// Lo que vale cada condición (bit n = la condición n). Si cambió, una vuelta sin suceso lo
    /// deja anotado en los tensores, y el dibujo lo muestra ya.
    pub fn poner_condiciones(&mut self, valores: u128) {
        if valores != self.valores {
            self.valores = valores;
            self.d.vuelta(&Entrada::en(-1, -1, Suceso::Nada), valores);
        }
    }

    /// ¿Se puede elegir la orden `orden`? (Lo puede preguntar también un lanzador.)
    pub fn habilitado(&self, orden: u16) -> bool {
        let si = condicion_de(orden, self.si);
        si.is_empty() || self.condiciones.iter().position(|&c| c == si).is_some_and(|n| self.valores & (1 << n) != 0)
    }

    /// ¿Hay un menú abierto? (Mientras tanto, la barra se queda con el ratón y el teclado.)
    pub fn abierto(&self) -> bool {
        (1..R as u8).any(|e| self.d.tensor(e).is_some_and(|t| t.bits(c0::ESTADO) & estado::ABIERTO != 0))
    }

    /// Le pasa el suceso. Con un menú abierto toma todo; si no, solo lo del ratón (las teclas son
    /// de la app). Dice la orden si se eligió una.
    pub fn procesar(&mut self, ev: &Evento, puntero: Point2D, teclado: &Teclado) -> Option<u16> {
        self.procesar_con_cambio(ev, puntero, teclado).1
    }

    /// Lo mismo que [`BarraDeMenus::procesar`], y antes dice si cambió algo de lo que se ve (el
    /// puntero sobre otro título u otra orden, una lista abierta o cerrada): hay que dibujarla.
    pub fn procesar_con_cambio(&mut self, ev: &Evento, puntero: Point2D, teclado: &Teclado) -> (bool, Option<u16>) {
        let es_tecla = matches!(ev, Evento::TeclaPresionada(_) | Evento::TeclaLiberada(_));
        if es_tecla && !self.abierto() {
            return (false, None);
        }
        let antes = self.lo_que_se_ve();
        let s = self.d.vuelta(&Entrada::de_evento(ev, puntero).con_teclado(*teclado), self.valores);
        let orden = s.funciones().iter().filter_map(|&f| self.orden.get(f as usize).copied()).last();
        (antes != self.lo_que_se_ve(), orden)
    }

    /// De cada widget, lo que cambia su dibujo: el estado (encima, abierto…) y la orden marcada.
    fn lo_que_se_ve(&self) -> [(u128, i64); R] {
        core::array::from_fn(|e| self.d.tensor(e as u8).map_or((0, 0), |t| (t.bits(c0::ESTADO), t.entero(c0::MARCADO))))
    }

    /// Dibuja la barra y sus títulos (sin las listas).
    pub fn dibujar(&self, s: &Surface, p: &Paleta) {
        crate::capas::dibujar_widgets(s, p, &self.d, &[]);
    }

    /// Dibuja la lista abierta, encima de lo demás.
    pub fn dibujar_lista(&self, s: &Surface, p: &Paleta) {
        crate::capas::dibujar_listas(s, p, &self.d, &[]);
    }

    /// El centro del título `i` (0: el primero): para apuntarle (las pruebas de las apps).
    pub fn centro_titulo(&self, i: u8) -> Point2D {
        let r = self.d.tensor(i + 1).map(|t| t.rect(Dir::c0(c0::LUGAR_X))).unwrap_or([Q64::CERO; 4]);
        Point2D::new((r[0].piso() + r[2].piso() / 2) as i32, (r[1].piso() + r[3].piso() / 2) as i32)
    }

    /// El director (para leer los tensores).
    pub fn director(&self) -> &Director<'static, [TensorWidget; R], R, O> {
        &self.d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::ItemMenu;

    #[test]
    fn dos_ordenes_con_el_mismo_texto_se_ven() {
        const A: &[ItemMenu] = &[ItemMenu::nuevo("Abrir", "", 1), ItemMenu::nuevo("Guardar", "", 2)];
        const B: &[ItemMenu] = &[ItemMenu::nuevo("Ver", "", 3), ItemMenu::nuevo("Guardar", "", 4)];
        const C: &[ItemMenu] = &[ItemMenu::nuevo("Ver", "", 3), ItemMenu::nuevo("Guardar", "", 2)];
        const D: &[ItemMenu] = &[ItemMenu::nuevo("x", "", 1), ItemMenu::nuevo("x", "", 2)];
        assert!(!cada_texto_una_orden(&[Menu { titulo: "a", items: A }, Menu { titulo: "b", items: B }]), "«Guardar» a dos órdenes");
        assert!(cada_texto_una_orden(&[Menu { titulo: "a", items: A }, Menu { titulo: "c", items: C }]), "la misma orden en dos menús");
        assert!(!cada_texto_una_orden(&[Menu { titulo: "a", items: D }]));
        assert_eq!(condicion_de(4, &[(4, "hay")]), "hay");
        assert_eq!(condicion_de(5, &[(4, "hay")]), "");
        assert_eq!(cuantas_ordenes(&[Menu { titulo: "a", items: A }, Menu { titulo: "b", items: B }]), 4);
    }
}
