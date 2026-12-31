//! La forma corta de declarar una ventana: un widget por renglón, encadenados.
//!
//! ```text
//!  static VENTANA: Relaciones<2, 0> = Relaciones::nueva()
//!      .etiqueta("Hola, mundo", en(40, 40, 300, 30))
//!      .boton("Salir", en(40, 90, 110, 34), SALIR).sugerido();
//! ```
//!
//! Cada renglón hace lo mismo que la forma larga (`declarar(r.agregar(...))`): si algo no entra
//! o no existe, la compilación se corta con el mensaje. Las dos formas dan la misma tabla.

use rustgraph_catalogo::variante;
use rustgraph_catalogo::widget;

use crate::relaciones::declarar;
use crate::relaciones::Lugar;
use crate::relaciones::Relaciones;
use motor::q64::Q64;

/// Un lugar fijo, en píxeles: `x`, `y`, ancho y alto.
///
/// ```text
///  en(40, 90, 110, 34)   →   x 40, y 90, de 110 × 34
/// ```
pub const fn en(x: i64, y: i64, ancho: i64, alto: i64) -> Lugar {
    Lugar::En([Q64::de_entero(x), Q64::de_entero(y), Q64::de_entero(ancho), Q64::de_entero(alto)])
}

/// Solo dónde empieza, en píxeles: el tamaño lo da lo que muestra (el texto de una etiqueta;
/// el de un botón, con su relleno). Al cargar, RustGraph lo mide.
///
/// ```text
///  desde(40, 40)   →   x 40, y 40, del tamaño de su texto
/// ```
pub const fn desde(x: i64, y: i64) -> Lugar {
    en(x, y, 0, 0)
}

impl<const R: usize, const O: usize> Relaciones<R, O> {
    /// Cualquier widget del catálogo: `.con(widget::DESLIZADOR, "Velocidad", lugar, "velocidad")`.
    pub const fn con(mut self, widget: u8, texto: &'static str, lugar: Lugar, destino: &'static str) -> Self {
        declarar(self.agregar(widget, texto, lugar, destino));
        self
    }

    /// Un texto que no hace nada al tocarlo.
    pub const fn etiqueta(self, texto: &'static str, lugar: Lugar) -> Self {
        self.con(widget::ETIQUETA, texto, lugar, "")
    }

    /// Un botón: al tocarlo, corre `destino` (una función de la app o una acción, como `SALIR`).
    pub const fn boton(self, texto: &'static str, lugar: Lugar, destino: &'static str) -> Self {
        self.con(widget::BOTON, texto, lugar, destino)
    }

    /// Una casilla que se marca y se desmarca: cada vez, corre `destino`.
    pub const fn casilla(self, texto: &'static str, lugar: Lugar, destino: &'static str) -> Self {
        self.con(widget::CASILLA, texto, lugar, destino)
    }

    /// Un campo para escribir: al terminar, corre `destino`.
    pub const fn campo(self, texto: &'static str, lugar: Lugar, destino: &'static str) -> Self {
        self.con(widget::CAMPO, texto, lugar, destino)
    }

    /// El último widget, con la variante `v` del catálogo.
    pub const fn con_variante(mut self, v: u8) -> Self {
        declarar(self.variante(v));
        self
    }

    /// El último widget, con su color propio (0xRRGGBB), sin importar lo que hace ni lo que
    /// dice: `.boton("Marcha", lugar, "marcha").color(VERDE)` o `.color(0x2E7D32)`.
    pub const fn color(mut self, c: u32) -> Self {
        declarar(self.poner_color(c));
        self
    }

    /// El último botón, con relieve: sombra abajo, más claro arriba y hundido al apretarlo.
    /// Se suma a la variante y al color: `.sugerido().color(VERDE).relieve()`.
    pub const fn relieve(mut self) -> Self {
        declarar(self.poner_relieve());
        self
    }

    /// El último botón, con las puntas de medio círculo (la píldora): oblongo si es más ancho
    /// que alto, y circular si el ancho es igual al alto.
    pub const fn oblongo(mut self) -> Self {
        declarar(self.pildora());
        self
    }

    /// El último widget, resaltado: el que se espera que se toque.
    pub const fn sugerido(self) -> Self {
        self.con_variante(variante::SUGERIDO)
    }

    /// El último widget, en rojo: lo que borra o no tiene vuelta atrás.
    pub const fn destructivo(self) -> Self {
        self.con_variante(variante::DESTRUCTIVO)
    }

    /// El último widget, sin fondo ni borde hasta que se acerca el puntero.
    pub const fn plano(self) -> Self {
        self.con_variante(variante::PLANO)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    /// La forma larga, como la escribe el hola de antes.
    fn larga() -> Relaciones<2, 0> {
        let mut r = Relaciones::nueva();
        declarar(r.agregar(widget::ETIQUETA, "Hola, mundo", Lugar::En([Q64::de_entero(40), Q64::de_entero(40), Q64::de_entero(300), Q64::de_entero(30)]), ""));
        declarar(r.agregar(widget::BOTON, "Salir", Lugar::En([Q64::de_entero(40), Q64::de_entero(90), Q64::de_entero(110), Q64::de_entero(34)]), "salir"));
        declarar(r.variante(variante::SUGERIDO));
        r
    }

    const CORTA: Relaciones<2, 0> = Relaciones::nueva().etiqueta("Hola, mundo", en(40, 40, 300, 30)).boton("Salir", en(40, 90, 110, 34), "salir").sugerido();

    #[test]
    fn la_forma_corta_da_la_misma_tabla_que_la_larga() {
        let (a, b) = (larga(), CORTA);
        for e in 0..2 {
            assert_eq!(a.fila(e), b.fila(e), "fila {e}");
        }
        assert_eq!(b.fila(1).map(|f| f.variante), Some(variante::SUGERIDO));
    }

    #[test]
    fn cada_forma_corta_pone_su_widget() {
        const R: Relaciones<4, 0> = Relaciones::nueva()
            .casilla("Ver", en(0, 0, 10, 10), "ver")
            .campo("", en(0, 20, 10, 10), "nombre")
            .con(widget::DESLIZADOR, "", en(0, 40, 10, 10), "")
            .boton("Borrar", en(0, 60, 10, 10), "borrar")
            .destructivo();
        let w: std::vec::Vec<_> = (0..4).map(|e| R.fila(e).map(|f| (f.widget, f.destino))).collect();
        assert_eq!(w, [Some((widget::CASILLA, "ver")), Some((widget::CAMPO, "nombre")), Some((widget::DESLIZADOR, "")), Some((widget::BOTON, "borrar"))]);
        assert_eq!(R.fila(3).map(|f| f.variante), Some(variante::DESTRUCTIVO));
        const P: Relaciones<1, 0> = Relaciones::nueva().boton("", en(0, 0, 1, 1), "").plano();
        assert_eq!(P.fila(0).map(|f| f.variante), Some(variante::PLANO));
    }

    #[test]
    fn el_color_propio_se_guarda_sin_pisar_la_variante() {
        const C: Relaciones<1, 0> = Relaciones::nueva().boton("Marcha", en(0, 0, 10, 10), "").color(0x2E7D32).sugerido();
        let f = C.fila(0).unwrap();
        assert_eq!((f.color, f.variante), (Some(0x2E7D32), variante::SUGERIDO));
        // En el tensor, la variante y el color van en la misma casilla y no se pisan.
        let mut t = crate::TensorWidget::nuevo();
        assert!(t.poner_variante(rustgraph_catalogo::capa::CONTENIDO, variante::PLANO));
        assert_eq!(t.color(), None, "sin color propio: el del tema");
        t.poner_color(0x000000);
        assert_eq!(t.color(), Some(0), "el negro también es un color");
        t.poner_color(0x2E7D32);
        assert!(t.poner_variante(rustgraph_catalogo::capa::CONTENIDO, variante::SUGERIDO));
        assert_eq!((t.color(), t.variante(rustgraph_catalogo::capa::CONTENIDO)), (Some(0x2E7D32), variante::SUGERIDO));
    }

    #[test]
    fn el_color_no_queda_colgado_para_los_que_siguen() {
        const R: Relaciones<4, 0> = Relaciones::nueva()
            .boton("Marcha", en(0, 0, 10, 10), "marcha").color(0x2E7D32)
            .boton("Pausa", en(0, 20, 10, 10), "pausa")
            .boton("Parada", en(0, 40, 10, 10), "parada").color(0xD32F2F)
            .etiqueta("Ayuda", en(0, 60, 10, 10));
        let colores: std::vec::Vec<_> = (0..4).map(|e| R.fila(e).unwrap().color).collect();
        assert_eq!(colores, [Some(0x2E7D32), None, Some(0xD32F2F), None], "cada uno el suyo; sin color, el del tema");
    }

    #[test]
    fn el_relieve_es_del_boton_y_no_se_arrastra() {
        const R: Relaciones<2, 0> = Relaciones::nueva().boton("A", en(0, 0, 10, 10), "").relieve().boton("B", en(0, 20, 10, 10), "");
        assert_eq!((R.fila(0).unwrap().relieve, R.fila(1).unwrap().relieve), (true, false));
        let mut r = Relaciones::<1, 0>::nueva().etiqueta("a", en(0, 0, 1, 1));
        assert_eq!(r.poner_relieve(), Err(crate::ErrorRelacion::RelieveSinBoton));
    }

    #[test]
    fn oblongo_es_la_pildora_del_boton() {
        const R: Relaciones<2, 0> = Relaciones::nueva().boton("A", en(0, 0, 40, 40), "").oblongo().boton("B", en(0, 50, 80, 30), "");
        assert_eq!((R.fila(0).unwrap().pildora, R.fila(1).unwrap().pildora), (true, false));
    }

    #[test]
    #[should_panic(expected = "0xRRGGBB")]
    fn un_color_que_no_entra_se_dice() {
        let _ = Relaciones::<1, 0>::nueva().etiqueta("a", en(0, 0, 1, 1)).color(0x1_000000);
    }

    #[test]
    #[should_panic(expected = "ya hay 128 widgets")]
    fn lo_que_no_entra_se_dice_igual_que_en_la_forma_larga() {
        // En una constante, esto corta la compilación; acá, la prueba.
        let _ = Relaciones::<1, 0>::nueva().etiqueta("a", en(0, 0, 1, 1)).etiqueta("b", en(0, 0, 1, 1));
    }
}
