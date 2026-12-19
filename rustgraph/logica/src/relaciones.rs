//! La tabla de Relaciones: lo único que escribe el programador. Una fila por widget usado: qué
//! widget es, qué etiqueta lleva, dónde va y adónde lleva (`→ guardar`, una clave foránea hacia
//! una función de la app). El número de la fila es la **entidad** del bus: dice *cuál* es («el
//! botón Guardar de esta ventana»), mientras la clave del catálogo dice *qué* es.
//!
//! Todo se declara de a uno. La excepción son las opciones de una caja: van debajo de ella,
//! porque se navegan juntas, y se guardan seguidas en su propia lista.
//!
//! Los textos son `&'static str`: las declaraciones se compilan con el programa. Se pueden
//! escribir como una constante ([`declarar`]): un error al declarar sale al compilar, no al
//! correr. Los destinos, las condiciones (`si hay_codigo`) y los textos de la app se buscan en la
//! app al cargar (lo hace el director); acá se revisan los topes, y todo error se dice en
//! castellano y con cómo arreglarlo.

use crate::widgets::def;
use motor::q64::Q64;

/// Filas a lo sumo: la entidad tiene 7 bits en la cabecera del bus.
pub const MAX_ENTIDADES: usize = 128;

/// Dónde va un widget.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Lugar {
    /// Un rectángulo en píxeles: x, y, ancho, alto.
    En([Q64; 4]),
    /// En el borde derecho del panel que se nombra (su lugar lo calcula el director con el
    /// panel y el ancho de las opciones).
    BordeDerecho(&'static str),
}

/// Una fila: un widget usado.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Relacion {
    /// Su número en el catálogo Widgets.
    pub widget: u8,
    pub etiqueta: &'static str,
    pub lugar: Lugar,
    /// La función de la app adonde lleva ("" si no lleva a ninguna: la caja lleva por cada
    /// opción).
    pub destino: &'static str,
    /// Sus opciones: desde `primera`, `opciones` seguidas en la lista de opciones.
    pub primera: u16,
    pub opciones: u16,
    /// Su variante (`rustgraph_catalogo::variante`): el mismo widget con otro aspecto.
    pub variante: u8,
}

/// Una opción de una caja (un renglón). Se arma por partes:
/// `Opcion::nueva("Preguntar", "preguntar").atajo("Enter").si("puede_preguntar")`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Opcion {
    pub texto: &'static str,
    /// El atajo, a la derecha y apagado ("" si no tiene).
    pub atajo: &'static str,
    /// O, en lugar del atajo, un texto de la app que cambia (el modelo elegido): su nombre.
    pub atajo_de: &'static str,
    /// La condición de la app que la habilita ("" = siempre).
    pub si: &'static str,
    pub destino: &'static str,
    /// Otra opción en su lugar, cuando se cumple su condición (en el mismo renglón: «Preguntar»
    /// o, mientras llega la respuesta, «Parar la respuesta»). Habilitada mientras se muestra.
    pub en_lugar: EnLugar,
}

/// La opción que va en lugar de otra ("" en `texto` = ninguna).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EnLugar {
    pub texto: &'static str,
    pub si: &'static str,
    pub destino: &'static str,
}

impl EnLugar {
    pub const NINGUNA: EnLugar = EnLugar { texto: "", si: "", destino: "" };
}

impl Opcion {
    /// Una opción con su texto y adónde lleva; lo demás, nada.
    pub const fn nueva(texto: &'static str, destino: &'static str) -> Opcion {
        Opcion { texto, atajo: "", atajo_de: "", si: "", destino, en_lugar: EnLugar::NINGUNA }
    }

    pub const fn atajo(mut self, atajo: &'static str) -> Opcion {
        self.atajo = atajo;
        self
    }

    pub const fn atajo_de(mut self, texto_de_la_app: &'static str) -> Opcion {
        self.atajo_de = texto_de_la_app;
        self
    }

    pub const fn si(mut self, condicion: &'static str) -> Opcion {
        self.si = condicion;
        self
    }

    /// `o "Parar la respuesta" si corriendo → parar`.
    pub const fn o(mut self, texto: &'static str, si: &'static str, destino: &'static str) -> Opcion {
        self.en_lugar = EnLugar { texto, si, destino };
        self
    }
}

/// Lo que puede salir mal al declarar.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorRelacion {
    /// No existe ese widget en el catálogo.
    WidgetDesconocido(u8),
    /// Ya hay tantos widgets como entidades tiene el bus (o como filas dio la app).
    Llena,
    /// Una opción sin una caja arriba.
    OpcionSinCaja,
    /// Ese widget no lleva opciones.
    NoLlevaOpciones,
    /// La caja ya tiene todas las opciones que puede llevar.
    DemasiadasOpciones,
    /// La lista de opciones que dio la app está llena.
    SinLugarParaOpciones,
    /// Una opción en lugar de otra sin su condición.
    SinCondicionEnLugar,
    /// Una variante sin un widget arriba.
    VarianteSinWidget,
    /// No hay ninguna variante con ese número.
    VarianteDesconocida(u8),
}

impl ErrorRelacion {
    /// Qué pasó y cómo arreglarlo, en castellano.
    pub const fn mensaje(self) -> &'static str {
        match self {
            ErrorRelacion::WidgetDesconocido(_) => "no hay ningún widget con ese número en el catálogo; usá una palabra del catálogo Widgets",
            ErrorRelacion::Llena => "ya hay 128 widgets en esta ventana (o los que diste de lugar); repartilos en otra ventana o da más lugar",
            ErrorRelacion::OpcionSinCaja => "esta opción no tiene una caja arriba; escribí la caja primero y las opciones debajo",
            ErrorRelacion::NoLlevaOpciones => "el widget de arriba no lleva opciones; las opciones van debajo de una caja",
            ErrorRelacion::DemasiadasOpciones => "una caja lleva a lo sumo 128 opciones; repartilas en dos cajas",
            ErrorRelacion::SinLugarParaOpciones => "no queda lugar para más opciones en la lista que diste; da más lugar",
            ErrorRelacion::SinCondicionEnLugar => "la opción que va en lugar de otra necesita su condición (si …); sin ella no se sabe cuándo mostrarla",
            ErrorRelacion::VarianteSinWidget => "esta variante no tiene un widget arriba; escribí el widget primero y la variante después",
            ErrorRelacion::VarianteDesconocida(_) => "no hay ninguna variante con ese número; usá una de rustgraph_catalogo::variante",
        }
    }
}

/// Para declarar como constante: un error al declarar para la compilación con su mensaje.
/// `declarar(r.opcion(Opcion::nueva("Guardar", "guardar")));`
pub const fn declarar<T: Copy>(r: Result<T, ErrorRelacion>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("{}", e.mensaje()),
    }
}

/// La tabla: `R` filas y `O` opciones en total (las elige la app, con sus topes).
#[derive(Clone, Debug)]
pub struct Relaciones<const R: usize, const O: usize> {
    filas: [Option<Relacion>; R],
    n: usize,
    opciones: [Option<Opcion>; O],
    n_opciones: usize,
    /// La versión de los catálogos con que se declararon (ver `rustgraph_catalogo::VERSION`).
    version: u16,
}

impl<const R: usize, const O: usize> Default for Relaciones<R, O> {
    fn default() -> Self {
        Self::nueva()
    }
}

impl<const R: usize, const O: usize> Relaciones<R, O> {
    /// Relaciones vacías, con la versión de los catálogos de este RustGraph.
    pub const fn nueva() -> Self {
        Relaciones { filas: [None; R], n: 0, opciones: [None; O], n_opciones: 0, version: rustgraph_catalogo::VERSION }
    }

    /// Las mismas relaciones, declaradas para otra versión de los catálogos (p. ej. las que se
    /// leen de un archivo guardado). El director la revisa al cargar.
    pub const fn con_version(mut self, version: u16) -> Self {
        self.version = version;
        self
    }

    /// La versión de los catálogos con que se declararon.
    pub const fn version(&self) -> u16 {
        self.version
    }

    /// Declara un widget. Devuelve su entidad.
    pub const fn agregar(&mut self, widget: u8, etiqueta: &'static str, lugar: Lugar, destino: &'static str) -> Result<u8, ErrorRelacion> {
        if def(widget).is_none() {
            return Err(ErrorRelacion::WidgetDesconocido(widget));
        }
        if self.n >= R || self.n >= MAX_ENTIDADES {
            return Err(ErrorRelacion::Llena);
        }
        self.filas[self.n] = Some(Relacion { widget, etiqueta, lugar, destino, primera: self.n_opciones as u16, opciones: 0, variante: 0 });
        self.n += 1;
        Ok((self.n - 1) as u8)
    }

    /// Declara una opción debajo del último widget (que tiene que llevar opciones).
    pub const fn opcion(&mut self, o: Opcion) -> Result<(), ErrorRelacion> {
        if self.n == 0 {
            return Err(ErrorRelacion::OpcionSinCaja);
        }
        let Some(mut fila) = self.filas[self.n - 1] else {
            return Err(ErrorRelacion::OpcionSinCaja);
        };
        let max = match def(fila.widget) {
            Some(w) => w.max_opciones,
            None => 0,
        };
        if max == 0 {
            return Err(ErrorRelacion::NoLlevaOpciones);
        }
        if fila.opciones as i64 >= max {
            return Err(ErrorRelacion::DemasiadasOpciones);
        }
        if self.n_opciones >= O {
            return Err(ErrorRelacion::SinLugarParaOpciones);
        }
        if !o.en_lugar.texto.is_empty() && o.en_lugar.si.is_empty() {
            return Err(ErrorRelacion::SinCondicionEnLugar);
        }
        self.opciones[self.n_opciones] = Some(o);
        self.n_opciones += 1;
        fila.opciones += 1;
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Le da una variante al último widget declarado (`rustgraph_catalogo::variante`):
    /// `declarar(r.variante(variante::SUGERIDO))`.
    pub const fn variante(&mut self, v: u8) -> Result<(), ErrorRelacion> {
        if v >= rustgraph_catalogo::variante::N {
            return Err(ErrorRelacion::VarianteDesconocida(v));
        }
        if self.n == 0 {
            return Err(ErrorRelacion::VarianteSinWidget);
        }
        let Some(mut fila) = self.filas[self.n - 1] else {
            return Err(ErrorRelacion::VarianteSinWidget);
        };
        fila.variante = v;
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Cuántos widgets hay.
    pub const fn len(&self) -> usize {
        self.n
    }

    pub const fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// La fila de una entidad.
    pub fn fila(&self, entidad: u8) -> Option<&Relacion> {
        self.filas.get(entidad as usize)?.as_ref()
    }

    /// Las opciones de una entidad, en orden.
    pub fn opciones_de(&self, entidad: u8) -> impl Iterator<Item = &Opcion> {
        let (desde, cuantas) = self.fila(entidad).map_or((0, 0), |f| (f.primera as usize, f.opciones as usize));
        self.opciones[desde..desde + cuantas].iter().flatten()
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use rustgraph_catalogo::widget;

    /// El ensayo de la norma: la caja del panel IA.
    fn ia() -> Relaciones<8, 16> {
        let mut r = Relaciones::nueva();
        let e = r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        assert_eq!(e, 0, "la primera fila es la entidad 0");
        r.opcion(Opcion::nueva("Preguntar", "preguntar").atajo("Enter")).unwrap();
        r.opcion(Opcion::nueva("Explicar el código", "explicar")).unwrap();
        r.opcion(Opcion::nueva("Insertar el código", "insertar").si("hay_codigo")).unwrap();
        r
    }

    #[test]
    fn la_variante_va_en_el_ultimo_y_lo_que_no_existe_lo_dice() {
        use rustgraph_catalogo::variante;
        let mut r: Relaciones<2, 0> = Relaciones::nueva();
        assert_eq!(r.variante(variante::SUGERIDO), Err(ErrorRelacion::VarianteSinWidget));
        r.agregar(widget::BOTON, "Guardar", Lugar::En([Q64::CERO; 4]), "guardar").unwrap();
        assert_eq!(r.variante(9), Err(ErrorRelacion::VarianteDesconocida(9)));
        r.variante(variante::SUGERIDO).unwrap();
        assert_eq!(r.fila(0).unwrap().variante, variante::SUGERIDO);
        assert_eq!(r.opcion(Opcion::nueva("x", "x")), Err(ErrorRelacion::NoLlevaOpciones), "el botón no lleva opciones");
    }

    #[test]
    fn la_caja_del_ensayo_queda_declarada() {
        let r = ia();
        assert_eq!(r.len(), 1);
        let f = r.fila(0).unwrap();
        assert_eq!((f.widget, f.lugar, f.opciones), (widget::CAJA, Lugar::BordeDerecho("IA"), 3));
        let textos: std::vec::Vec<_> = r.opciones_de(0).map(|o| (o.texto, o.si, o.destino)).collect();
        assert_eq!(textos, [("Preguntar", "", "preguntar"), ("Explicar el código", "", "explicar"), ("Insertar el código", "hay_codigo", "insertar")]);
        assert_eq!(r.opciones_de(5).count(), 0, "una entidad que no existe no tiene opciones");
    }

    #[test]
    fn las_opciones_de_cada_caja_quedan_separadas() {
        let mut r = ia();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("Terminal"), "").unwrap();
        r.opcion(Opcion::nueva("Limpiar", "limpiar")).unwrap();
        assert_eq!(r.opciones_de(0).count(), 3);
        assert_eq!(r.opciones_de(1).map(|o| o.texto).collect::<std::vec::Vec<_>>(), ["Limpiar"]);
    }

    #[test]
    fn los_errores_se_dicen_al_declarar() {
        let mut r: Relaciones<2, 4> = Relaciones::nueva();
        assert_eq!(r.opcion(Opcion::nueva("Suelta", "x")), Err(ErrorRelacion::OpcionSinCaja));
        assert_eq!(r.agregar(99, "", Lugar::En([Q64::CERO; 4]), ""), Err(ErrorRelacion::WidgetDesconocido(99)));
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("A"), "").unwrap();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("B"), "").unwrap();
        assert_eq!(r.agregar(widget::CAJA, "", Lugar::BordeDerecho("C"), ""), Err(ErrorRelacion::Llena));
        assert_eq!(r.opcion(Opcion::nueva("Preguntar", "x").o("Parar", "", "parar")), Err(ErrorRelacion::SinCondicionEnLugar));
        for _ in 0..4 {
            r.opcion(Opcion::nueva("o", "x")).unwrap();
        }
        assert_eq!(r.opcion(Opcion::nueva("o", "x")), Err(ErrorRelacion::SinLugarParaOpciones));
        for e in [ErrorRelacion::SinCondicionEnLugar, ErrorRelacion::Llena, ErrorRelacion::OpcionSinCaja, ErrorRelacion::NoLlevaOpciones, ErrorRelacion::DemasiadasOpciones, ErrorRelacion::SinLugarParaOpciones, ErrorRelacion::WidgetDesconocido(1)] {
            assert!(e.mensaje().contains(';'), "cada error dice qué pasó y cómo arreglarlo: {e:?}");
        }
    }

    /// Declarada como constante: si tuviera un error, no compilaría.
    const DECLARADA: Relaciones<1, 2> = {
        let mut r = Relaciones::nueva();
        declarar(r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), ""));
        declarar(r.opcion(Opcion::nueva("Preguntar", "preguntar").atajo("Enter").si("puede").o("Parar", "corriendo", "parar")));
        declarar(r.opcion(Opcion::nueva("Modelo", "modelo").atajo_de("modelo")));
        r
    };

    #[test]
    fn se_declara_como_constante() {
        let o: std::vec::Vec<_> = DECLARADA.opciones_de(0).collect();
        assert_eq!(o.len(), 2);
        assert_eq!((o[0].en_lugar.texto, o[0].en_lugar.si, o[0].en_lugar.destino), ("Parar", "corriendo", "parar"));
        assert_eq!(o[1].atajo_de, "modelo");
    }

    #[test]
    fn una_caja_lleva_a_lo_sumo_128_opciones() {
        let mut r: Relaciones<1, 200> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("A"), "").unwrap();
        for _ in 0..128 {
            r.opcion(Opcion::nueva("o", "x")).unwrap();
        }
        assert_eq!(r.opcion(Opcion::nueva("o", "x")), Err(ErrorRelacion::DemasiadasOpciones));
    }

    #[test]
    fn a_lo_sumo_128_entidades_aunque_la_app_de_mas_lugar() {
        let mut r: Relaciones<130, 0> = Relaciones::nueva();
        for _ in 0..MAX_ENTIDADES {
            r.agregar(widget::CAJA, "", Lugar::BordeDerecho("A"), "").unwrap();
        }
        assert_eq!(r.agregar(widget::CAJA, "", Lugar::BordeDerecho("A"), ""), Err(ErrorRelacion::Llena));
    }
}
