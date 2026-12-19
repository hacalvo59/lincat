//! El director de relaciones (La norma, 7 bis). Hace lo que una base de datos al unir tablas,
//! **una sola vez, al cargar**:
//!
//! 1. por cada fila de Relaciones busca el widget en su catálogo y saca su nodo de Lógica;
//! 2. busca las funciones del nodo;
//! 3. busca en la app los destinos (`→ guardar`), las condiciones (`si hay_codigo`) y los
//!    paneles;
//! 4. revisa los topes que dependen de la pantalla (que las opciones de una caja entren);
//! 5. si algo falta, lo dice al leer, en castellano y con cómo arreglarlo;
//! 6. deja armado un **plan fijo** (arreglos fijos, ya unidos) y llena los tensores.
//!
//! **En marcha no busca nada** ([`Director::vuelta`]): en cada vuelta del ciclo T borra los
//! avisos de la vuelta anterior, pone qué opciones están habilitadas según las condiciones de
//! la app, corre el plan de cada widget (el de más arriba primero: si toma el suceso, los de
//! abajo no lo ven) y devuelve qué funciones de la app hay que correr. La app no ve eventos ni
//! ciclos: solo corre `guardar`.
//!
//! Los tensores son lo grande: los da quien llama (`&mut [TensorWidget]`, del tamaño que dice
//! [`bytes_memoria`]).

use crate::entrada::{Entrada, Suceso};
use crate::funciones::{funcion, Funcion};
use crate::nodos::{nodo, MAX_FUNCIONES};
use crate::relaciones::{Lugar, Relaciones, MAX_ENTIDADES};
use crate::tensor::{c0, estado, Dir, TensorWidget, CAMBIO, CASILLAS, MATRICES};
use crate::widgets::def;
use core::fmt::Write;
use motor::q64::Q64;
use rustgraph_catalogo::{aviso, cat, Clave};
use rustgraph_texto::{ancho_texto_con, Fuente};

/// Nodos distintos a lo sumo en un plan.
pub const MAX_NODOS: usize = 16;
/// Paneles de la app a lo sumo.
pub const MAX_PANELES: usize = 16;
/// Condiciones de la app a lo sumo: una por bit de la máscara de la vuelta.
pub const MAX_CONDICIONES: usize = 128;
/// Sin destino o sin condición.
pub const NINGUNO: u16 = u16::MAX;

/// Las medidas de la caja (las mismas que los menús de `rustgraph-interfaz`).
pub mod medida {
    /// El alto de una opción.
    pub const ALTO_OPCION: i64 = 30;
    /// Entre el borde de la caja y las opciones.
    pub const MARGEN: i64 = 6;
    /// El relleno del texto dentro de la opción.
    pub const RELLENO: i64 = 12;
    /// Entre el texto y su atajo.
    pub const ENTRE_ATAJO: i64 = 24;
    /// Entre la caja y el borde del panel.
    pub const SEPARACION: i64 = 8;
    /// El ancho de la franja del borde que la hace aparecer.
    pub const FRANJA: i64 = 24;
}

/// Los bytes que tiene que dar quien llama para `n` widgets.
pub const fn bytes_memoria(n: usize) -> usize {
    n * core::mem::size_of::<TensorWidget>()
}

/// Lo que la app le dice al director al cargar: sus funciones, sus condiciones y sus paneles,
/// por nombre. El número de una función o de una condición es su lugar en la lista.
#[derive(Copy, Clone, Debug)]
pub struct Aplicacion<'a> {
    pub funciones: &'a [&'static str],
    pub condiciones: &'a [&'static str],
    pub paneles: &'a [(&'static str, [Q64; 4])],
    /// El ancho y el alto de la pantalla, en píxeles.
    pub pantalla: [Q64; 2],
}

/// Qué salió mal al cargar.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoError {
    /// Un widget apunta a un nodo que no existe (falla de RustGraph, no del programador).
    SinNodo,
    /// Un nodo usa una función que no existe (falla de RustGraph).
    SinFuncion,
    /// Demasiados nodos distintos para el plan.
    DemasiadosNodos,
    /// La app no tiene ese panel.
    SinPanel,
    /// La app no tiene esa función.
    SinDestino,
    /// La app no tiene esa condición.
    SinCondicion,
    /// La app dio más condiciones de las que entran en la máscara.
    DemasiadasCondiciones,
    /// La app dio más paneles de los que se guardan.
    DemasiadosPaneles,
    /// Las opciones de una caja no entran a lo alto.
    NoEntra,
    /// La caja no entra a lo ancho.
    MuyAncha,
    /// Hay más widgets que tensores.
    FaltanTensores,
}

/// Un error al cargar, con lo necesario para decirlo bien.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ErrorCarga {
    pub tipo: TipoError,
    /// La fila de Relaciones (la entidad).
    pub entidad: u8,
    /// El nombre que no se encontró, o el panel de la caja.
    pub nombre: &'static str,
    /// El nombre parecido que sí existe.
    pub sugerencia: Option<&'static str>,
    /// Cuántas hay y cuántas entran (opciones, widgets, condiciones…).
    pub tiene: usize,
    pub entran: usize,
}

impl ErrorCarga {
    const fn nuevo(tipo: TipoError, entidad: u8) -> Self {
        ErrorCarga { tipo, entidad, nombre: "", sugerencia: None, tiene: 0, entran: 0 }
    }

    /// Escribe qué pasó y cómo arreglarlo, en castellano. Devuelve lo escrito (si no entra en
    /// `buf`, lo corta).
    pub fn escribir<'b>(&self, buf: &'b mut [u8]) -> &'b str {
        let mut w = Escritor { buf, n: 0 };
        let _ = self.decir(&mut w);
        let n = w.n;
        let buf = w.buf;
        // Se corta en un carácter entero.
        let mut fin = n;
        while core::str::from_utf8(&buf[..fin]).is_err() {
            fin -= 1;
        }
        core::str::from_utf8(&buf[..fin]).unwrap_or("")
    }

    fn decir(&self, w: &mut Escritor) -> core::fmt::Result {
        let (n, t, e) = (self.nombre, self.tiene, self.entran);
        match self.tipo {
            TipoError::SinNodo => write!(w, "el widget de la fila {} apunta a un nodo de lógica que no existe; es una falla de RustGraph, avisá", self.entidad),
            TipoError::SinFuncion => write!(w, "el nodo de lógica del widget de la fila {} usa una función que no existe; es una falla de RustGraph, avisá", self.entidad),
            TipoError::DemasiadosNodos => write!(w, "hay más de {MAX_NODOS} nodos de lógica distintos en esta ventana; repartí los widgets en otra ventana"),
            TipoError::SinPanel => {
                write!(w, "no hay ningún panel «{n}» en la app")?;
                sugerir(w, self.sugerencia, "agregá el panel a la app o corregí el nombre")
            }
            TipoError::SinDestino => {
                write!(w, "no hay ninguna función «{n}» en la app")?;
                sugerir(w, self.sugerencia, "agregá la función a la app o corregí el nombre")
            }
            TipoError::SinCondicion => {
                write!(w, "no hay ninguna condición «{n}» en la app")?;
                sugerir(w, self.sugerencia, "agregá la condición a la app o corregí el nombre")
            }
            TipoError::DemasiadasCondiciones => write!(w, "la app tiene {t} condiciones y entran {e}; juntá las que van siempre juntas"),
            TipoError::DemasiadosPaneles => write!(w, "la app tiene {t} paneles y se guardan {e}; nombrá solo los que llevan cajas"),
            TipoError::NoEntra => write!(w, "la caja del panel «{n}» tiene {t} opciones y entran {e}; agrandá el panel o sacá {}", t.saturating_sub(e)),
            TipoError::MuyAncha => write!(w, "la caja del panel «{n}» no entra a lo ancho; acortá los textos de sus opciones"),
            TipoError::FaltanTensores => write!(w, "hay {t} widgets y diste lugar para {e}; da más lugar (bytes_memoria)"),
        }
    }
}

fn sugerir(w: &mut Escritor, s: Option<&str>, si_no: &str) -> core::fmt::Result {
    match s {
        Some(s) => write!(w, "; ¿quisiste decir «{s}»?"),
        None => write!(w, "; {si_no}"),
    }
}

/// Escribe en un arreglo fijo (sin memoria dinámica).
struct Escritor<'b> {
    buf: &'b mut [u8],
    n: usize,
}

impl Write for Escritor<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let cabe = (self.buf.len() - self.n).min(s.len());
        self.buf[self.n..self.n + cabe].copy_from_slice(&s.as_bytes()[..cabe]);
        self.n += cabe;
        Ok(())
    }
}

/// Lo que devuelve una vuelta.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Salida {
    /// El suceso fue de un widget: la app no lo ve.
    pub tomado: bool,
    /// Las funciones de la app que hay que correr (su número en `Aplicacion::funciones`), en
    /// orden.
    pub correr: [u16; MAX_ENTIDADES],
    pub n: usize,
}

impl Salida {
    const fn vacia() -> Self {
        Salida { tomado: false, correr: [NINGUNO; MAX_ENTIDADES], n: 0 }
    }

    /// Las funciones a correr.
    pub fn funciones(&self) -> &[u16] {
        &self.correr[..self.n]
    }
}

/// No hace nada: el relleno del plan.
fn nada(_: &mut TensorWidget, _: &Entrada) {}

/// El director, con su plan fijo ya armado.
pub struct Director<'a, const R: usize, const O: usize> {
    rel: &'a Relaciones<R, O>,
    tensores: &'a mut [TensorWidget],
    n: usize,
    /// Los nodos del plan, ya convertidos en funciones.
    plan: [[Funcion; MAX_FUNCIONES]; MAX_NODOS],
    largo: [u8; MAX_NODOS],
    numero_nodo: [u8; MAX_NODOS],
    n_nodos: usize,
    /// Por entidad: su nodo en el plan y su destino.
    nodo_de: [u8; R],
    destino: [u16; R],
    /// Por opción: su destino y su condición.
    op_destino: [u16; O],
    op_si: [u16; O],
    paneles: [(&'static str, [Q64; 4]); MAX_PANELES],
    n_paneles: usize,
    pantalla: [Q64; 2],
}

impl<'a, const R: usize, const O: usize> Director<'a, R, O> {
    /// Une las tablas, revisa todo y llena los tensores. Lo que falte lo dice acá.
    pub fn cargar(rel: &'a Relaciones<R, O>, app: &Aplicacion, tensores: &'a mut [TensorWidget]) -> Result<Self, ErrorCarga> {
        let n = rel.len();
        if tensores.len() < n {
            return Err(ErrorCarga { tiene: n, entran: tensores.len(), ..ErrorCarga::nuevo(TipoError::FaltanTensores, 0) });
        }
        if app.condiciones.len() > MAX_CONDICIONES {
            return Err(ErrorCarga { tiene: app.condiciones.len(), entran: MAX_CONDICIONES, ..ErrorCarga::nuevo(TipoError::DemasiadasCondiciones, 0) });
        }
        if app.paneles.len() > MAX_PANELES {
            return Err(ErrorCarga { tiene: app.paneles.len(), entran: MAX_PANELES, ..ErrorCarga::nuevo(TipoError::DemasiadosPaneles, 0) });
        }
        let mut d = Director {
            rel,
            tensores,
            n,
            plan: [[nada as Funcion; MAX_FUNCIONES]; MAX_NODOS],
            largo: [0; MAX_NODOS],
            numero_nodo: [0; MAX_NODOS],
            n_nodos: 0,
            nodo_de: [0; R],
            destino: [NINGUNO; R],
            op_destino: [NINGUNO; O],
            op_si: [NINGUNO; O],
            paneles: [("", [Q64::CERO; 4]); MAX_PANELES],
            n_paneles: app.paneles.len(),
            pantalla: app.pantalla,
        };
        d.paneles[..app.paneles.len()].copy_from_slice(app.paneles);
        for e in 0..n {
            d.unir(e as u8, app)?;
        }
        for e in 0..n {
            d.colocar(e as u8)?;
        }
        Ok(d)
    }

    /// Une una fila: su nodo, su destino y los de sus opciones; y le da su tensor.
    fn unir(&mut self, e: u8, app: &Aplicacion) -> Result<(), ErrorCarga> {
        let fila = *self.rel.fila(e).expect("la fila existe");
        let w = def(fila.widget).expect("Relaciones solo acepta widgets del catálogo");
        let nd = nodo(w.logica).ok_or(ErrorCarga::nuevo(TipoError::SinNodo, e))?;
        // El nodo entra al plan una sola vez, por más widgets que lo usen.
        let i = match self.numero_nodo[..self.n_nodos].iter().position(|&k| k == nd.numero) {
            Some(i) => i,
            None => {
                if self.n_nodos >= MAX_NODOS {
                    return Err(ErrorCarga::nuevo(TipoError::DemasiadosNodos, e));
                }
                let i = self.n_nodos;
                for (k, &g) in nd.funciones.iter().enumerate() {
                    self.plan[i][k] = funcion(g).ok_or(ErrorCarga::nuevo(TipoError::SinFuncion, e))?;
                }
                self.largo[i] = nd.funciones.len() as u8;
                self.numero_nodo[i] = nd.numero;
                self.n_nodos += 1;
                i
            }
        };
        self.nodo_de[e as usize] = i as u8;
        self.destino[e as usize] = buscar_nombre(fila.destino, app.funciones, TipoError::SinDestino, e)?;
        for (k, o) in self.rel.opciones_de(e).enumerate() {
            let j = fila.primera as usize + k;
            self.op_destino[j] = buscar_nombre(o.destino, app.funciones, TipoError::SinDestino, e)?;
            self.op_si[j] = buscar_nombre(o.si, app.condiciones, TipoError::SinCondicion, e)?;
        }
        if let Lugar::BordeDerecho(p) = fila.lugar {
            let nombres = self.nombres_paneles();
            buscar_nombre(p, nombres.as_slice(self.n_paneles), TipoError::SinPanel, e)?;
        }
        // El tensor: la carcasa del widget y la clave de su nodo.
        let t = &mut self.tensores[e as usize];
        *t = TensorWidget::nuevo();
        t.poner_bits(c0::ACTIVAS, w.activas as u128);
        t.poner_bits(c0::LOGICA, Clave::nueva(cat::LOGICA, nd.numero).bits() as u128);
        t.poner_entero(c0::RENGLONES, fila.opciones as i64);
        t.escribir(Dir::c0(c0::ALTO_RENGLON), Q64::de_entero(medida::ALTO_OPCION));
        t.escribir(Dir::c0(c0::MARGEN), Q64::de_entero(medida::MARGEN));
        Ok(())
    }

    fn nombres_paneles(&self) -> Nombres {
        let mut n = Nombres([""; MAX_PANELES]);
        for (i, p) in self.paneles[..self.n_paneles].iter().enumerate() {
            n.0[i] = p.0;
        }
        n
    }

    /// El lugar de un widget según dónde va. La caja del borde: pegada al borde derecho de su
    /// panel, con el ancho del texto más largo, arriba del panel si entra, y si no, sube hasta
    /// donde haga falta (lo mismo que `rustgraph-interfaz`).
    fn colocar(&mut self, e: u8) -> Result<(), ErrorCarga> {
        let fila = *self.rel.fila(e).expect("la fila existe");
        let q = Q64::de_entero;
        match fila.lugar {
            Lugar::En(r) => {
                self.tensores[e as usize].poner_rect(Dir::c0(c0::LUGAR_X), r);
            }
            Lugar::BordeDerecho(p) => {
                let panel = self.paneles[..self.n_paneles].iter().find(|x| x.0 == p).map(|x| x.1).expect("revisado al unir");
                let [px, py, pw, ph] = panel.map(|v| v.piso());
                let (derecha, pie) = (px + pw, py + ph);
                let mut ancho = 0;
                let mut cuantas = 0;
                for o in self.rel.opciones_de(e) {
                    let mut a = ancho_texto_con(o.texto, &Fuente::NORMAL) as i64;
                    if !o.atajo.is_empty() {
                        a += ancho_texto_con(o.atajo, &Fuente::PEQUENA) as i64 + medida::ENTRE_ATAJO;
                    }
                    ancho = ancho.max(a);
                    cuantas += 1;
                }
                let ancho = ancho + 2 * medida::RELLENO + 2 * medida::MARGEN;
                let alto = cuantas * medida::ALTO_OPCION + 2 * medida::MARGEN;
                let x = derecha - medida::SEPARACION - ancho;
                let y = (pie - medida::SEPARACION - alto).min(py + medida::SEPARACION);
                // Tiene que entrar en la pantalla: arriba, hasta el borde de arriba.
                let alto_pantalla = self.pantalla[1].piso();
                if y < 0 || y + alto > alto_pantalla {
                    let lugar = (pie - medida::SEPARACION).min(alto_pantalla) - 2 * medida::MARGEN;
                    let entran = (lugar.max(0) / medida::ALTO_OPCION) as usize;
                    return Err(ErrorCarga { nombre: p, tiene: cuantas as usize, entran, ..ErrorCarga::nuevo(TipoError::NoEntra, e) });
                }
                if x < 0 {
                    return Err(ErrorCarga { nombre: p, ..ErrorCarga::nuevo(TipoError::MuyAncha, e) });
                }
                let t = &mut self.tensores[e as usize];
                t.poner_rect(Dir::c0(c0::LUGAR_X), [q(x), q(y), q(ancho), q(alto)]);
                t.poner_rect(Dir::c0(c0::LLAMADA_X), [q(derecha - medida::FRANJA), q(py), q(medida::FRANJA), q(ph)]);
            }
        }
        Ok(())
    }

    /// Un panel cambió de lugar o de tamaño: se vuelven a colocar sus cajas. Si ya no entran,
    /// lo dice (y quedan donde estaban).
    pub fn poner_panel(&mut self, nombre: &str, r: [Q64; 4]) -> Result<(), ErrorCarga> {
        let Some(i) = self.paneles[..self.n_paneles].iter().position(|p| p.0 == nombre) else {
            return Err(ErrorCarga::nuevo(TipoError::SinPanel, 0));
        };
        let antes = self.paneles[i].1;
        self.paneles[i].1 = r;
        for e in 0..self.n {
            if matches!(self.rel.fila(e as u8).map(|f| f.lugar), Some(Lugar::BordeDerecho(p)) if p == nombre) {
                if let Err(err) = self.colocar(e as u8) {
                    self.paneles[i].1 = antes;
                    for k in 0..=e {
                        let _ = self.colocar(k as u8);
                    }
                    return Err(err);
                }
            }
        }
        Ok(())
    }

    /// Una vuelta del ciclo T. `condiciones`: bit n = la condición n de la app se cumple.
    pub fn vuelta(&mut self, entrada: &Entrada, condiciones: u128) -> Salida {
        let mut s = Salida::vacia();
        let mut e_vuelta = *entrada;
        // El de más arriba primero (el último declarado).
        for e in (0..self.n).rev() {
            let fila = *self.rel.fila(e as u8).expect("la fila existe");
            let t = &mut self.tensores[e];
            // El aviso dura una vuelta.
            t.poner_bits(c0::AVISO, 0);
            let mut hab: u128 = 0;
            for k in 0..fila.opciones as usize {
                let si = self.op_si[fila.primera as usize + k];
                if si == NINGUNO || condiciones & (1 << si) != 0 {
                    hab |= 1 << k;
                }
            }
            t.poner_bits(c0::HABILITADOS, hab);
            let i = self.nodo_de[e] as usize;
            for g in &self.plan[i][..self.largo[i] as usize] {
                g(t, &e_vuelta);
            }
            if t.bits(c0::AVISO) & (1 << aviso::TOCADO) != 0 {
                let destino = if fila.opciones > 0 {
                    let k = t.entero(c0::ELEGIDO);
                    if k >= 0 && k < fila.opciones as i64 { self.op_destino[fila.primera as usize + k as usize] } else { NINGUNO }
                } else {
                    self.destino[e]
                };
                if destino != NINGUNO && s.n < MAX_ENTIDADES {
                    s.correr[s.n] = destino;
                    s.n += 1;
                }
            }
            if t.bits(c0::ESTADO) & estado::TOMADO != 0 && !s.tomado {
                // Los de abajo ya no lo ven: les llega solo dónde está el puntero.
                s.tomado = true;
                e_vuelta.suceso = Suceso::Nada;
            }
        }
        s
    }

    /// El tensor de una entidad (para dibujarlo o leerlo).
    pub fn tensor(&self, entidad: u8) -> Option<&TensorWidget> {
        if (entidad as usize) < self.n { Some(&self.tensores[entidad as usize]) } else { None }
    }

    /// Qué matrices de una entidad cambiaron desde la última vez (bit n = la matriz n), y
    /// borra las señales: es lo que se manda por el bus como aviso de capa.
    pub fn tomar_cambios(&mut self, entidad: u8) -> u8 {
        let Some(t) = self.tensores.get_mut(entidad as usize).filter(|_| (entidad as usize) < self.n) else { return 0 };
        let mut m = 0u8;
        for mi in 0..MATRICES {
            if (0..CASILLAS).any(|c| t.control(Dir::nueva(mi as u8, c as u8)) & CAMBIO != 0) {
                m |= 1 << mi;
            }
        }
        t.limpiar_cambios();
        m
    }

    /// Cuántos widgets hay.
    pub const fn len(&self) -> usize {
        self.n
    }

    pub const fn is_empty(&self) -> bool {
        self.n == 0
    }
}

/// Los nombres de los paneles, en un arreglo fijo.
struct Nombres([&'static str; MAX_PANELES]);

impl Nombres {
    fn as_slice(&self, n: usize) -> &[&'static str] {
        &self.0[..n]
    }
}

/// El número de `nombre` en `lista` ("" = ninguno). Si no está, el error con el más
/// parecido.
fn buscar_nombre(nombre: &'static str, lista: &[&'static str], tipo: TipoError, e: u8) -> Result<u16, ErrorCarga> {
    if nombre.is_empty() {
        return Ok(NINGUNO);
    }
    if let Some(i) = lista.iter().position(|&x| x == nombre) {
        return Ok(i as u16);
    }
    Err(ErrorCarga { nombre, sugerencia: parecido(nombre, lista), ..ErrorCarga::nuevo(tipo, e) })
}

/// El nombre de la lista más parecido a `a`, si se parece lo bastante (a lo sumo un tercio
/// de letras cambiadas, y al menos una).
fn parecido(a: &str, lista: &[&'static str]) -> Option<&'static str> {
    let mut mejor: Option<(usize, &'static str)> = None;
    for &b in lista {
        if let Some(d) = distancia(a.as_bytes(), b.as_bytes()) {
            if d <= (a.len() / 3).max(1) && mejor.is_none_or(|(m, _)| d < m) {
                mejor = Some((d, b));
            }
        }
    }
    mejor.map(|(_, b)| b)
}

/// Cuántas letras hay que cambiar, agregar o sacar para pasar de `a` a `b` (`None` si alguno
/// pasa de 64 bytes). Dos filas fijas.
fn distancia(a: &[u8], b: &[u8]) -> Option<usize> {
    const MAX: usize = 64;
    if a.len() > MAX || b.len() > MAX {
        return None;
    }
    let mut antes = [0usize; MAX + 1];
    let mut ahora = [0usize; MAX + 1];
    for (j, v) in antes.iter_mut().enumerate().take(b.len() + 1) {
        *v = j;
    }
    for i in 1..=a.len() {
        ahora[0] = i;
        for j in 1..=b.len() {
            let cambio = antes[j - 1] + (a[i - 1] != b[j - 1]) as usize;
            ahora[j] = cambio.min(antes[j] + 1).min(ahora[j - 1] + 1);
        }
        antes = ahora;
    }
    Some(antes[b.len()])
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::tensor::NINGUNO as SIN_RENGLON;
    use rustgraph_catalogo::{capa, widget};
    use rustgraph_teclado::codigo;

    const FUNCIONES: [&str; 4] = ["preguntar", "explicar", "insertar", "limpiar"];
    const CONDICIONES: [&str; 1] = ["hay_codigo"];
    const HAY_CODIGO: u128 = 1;

    fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    /// El panel IA: 1000 × 400 en (0, 600), en una pantalla de 1000 × 1000.
    fn app() -> Aplicacion<'static> {
        static PANELES: [(&str, [Q64; 4]); 2] = [("IA", [Q64(0), Q64(600 << 64), Q64(1000 << 64), Q64(400 << 64)]), ("Terminal", [Q64(0), Q64(0), Q64(1000 << 64), Q64(600 << 64)])];
        Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, paneles: &PANELES, pantalla: [q(1000), q(1000)] }
    }

    /// El ensayo de la norma.
    fn ia() -> Relaciones<4, 300> {
        let mut r = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion("Preguntar", "Enter", "", "preguntar").unwrap();
        r.opcion("Explicar el código", "", "", "explicar").unwrap();
        r.opcion("Insertar el código", "", "hay_codigo", "insertar").unwrap();
        r
    }

    fn tensores() -> [TensorWidget; 4] {
        core::array::from_fn(|_| TensorWidget::nuevo())
    }

    /// El centro de la opción `k` de la entidad `e`.
    fn centro<const R: usize, const O: usize>(d: &Director<R, O>, e: u8, k: i64) -> (i64, i64) {
        let [x, y, w, _] = d.tensor(e).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        (x + w / 2, y + medida::MARGEN + k * medida::ALTO_OPCION + medida::ALTO_OPCION / 2)
    }

    fn texto(err: ErrorCarga) -> std::string::String {
        let mut b = [0u8; 256];
        std::string::String::from(err.escribir(&mut b))
    }

    #[test]
    fn la_caja_del_ensayo_se_carga_y_lleva_a_la_funcion_de_la_app() {
        let r = ia();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        let t = d.tensor(0).unwrap();
        // Pegada al borde derecho del panel, arriba, con sus 3 opciones.
        let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        assert_eq!((x + w, y, h), (1000 - 8, 608, 3 * 30 + 12));
        assert_eq!(t.entero(c0::RENGLONES), 3);
        assert!(!t.visible(), "nace escondida");
        assert!(t.encendida(capa::BORDE) && t.encendida(capa::SOMBRA));
        assert_eq!(t.bits(c0::LOGICA) as u16, Clave::nueva(cat::LOGICA, rustgraph_catalogo::logica::CAJA).bits());
        // Aparece en el borde; se toca «Explicar»; la app solo corre «explicar».
        assert_eq!(d.vuelta(&Entrada::en(990, 700, Suceso::Movio), 0).n, 0);
        assert!(d.tensor(0).unwrap().visible());
        let (cx, cy) = centro(&d, 0, 1);
        let s = d.vuelta(&Entrada::en(cx, cy, Suceso::Clic), 0);
        assert!(s.tomado);
        assert_eq!(s.funciones(), [1], "explicar es la función 1 de la app");
        assert!(!d.tensor(0).unwrap().visible());
        // La vuelta siguiente no repite nada: el aviso duró una vuelta.
        assert_eq!(d.vuelta(&Entrada::en(cx, cy, Suceso::Nada), 0).n, 0);
    }

    #[test]
    fn la_condicion_de_la_app_habilita_la_opcion() {
        let r = ia();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        d.vuelta(&Entrada::en(990, 700, Suceso::Movio), 0);
        let (cx, cy) = centro(&d, 0, 2);
        let s = d.vuelta(&Entrada::en(cx, cy, Suceso::Clic), 0);
        assert!(s.tomado && s.n == 0, "sin código, «Insertar» está apagada: el clic es de la caja pero no lleva a nada");
        let s = d.vuelta(&Entrada::en(cx, cy, Suceso::Clic), HAY_CODIGO);
        assert_eq!(s.funciones(), [2]);
    }

    #[test]
    fn el_de_arriba_toma_el_suceso_y_los_de_abajo_no_lo_ven() {
        // Dos cajas en el mismo panel: la segunda (declarada después) queda arriba.
        let mut r: Relaciones<4, 16> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion("Preguntar", "", "", "preguntar").unwrap();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion("Limpiar", "", "", "limpiar").unwrap();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        d.vuelta(&Entrada::en(990, 700, Suceso::Movio), 0);
        let (cx, cy) = centro(&d, 1, 0);
        let s = d.vuelta(&Entrada::en(cx, cy, Suceso::Clic), 0);
        assert_eq!(s.funciones(), [3], "solo la de arriba: limpiar");
        assert!(d.tensor(0).unwrap().visible(), "la de abajo no vio el clic");
    }

    #[test]
    fn un_nombre_mal_escrito_se_dice_al_cargar_con_el_parecido() {
        let mut r: Relaciones<2, 4> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion("Preguntar", "", "", "pregunatr").unwrap();
        let mut ts = tensores();
        let err = Director::cargar(&r, &app(), &mut ts).err().unwrap();
        assert_eq!((err.tipo, err.sugerencia), (TipoError::SinDestino, Some("preguntar")));
        assert_eq!(texto(err), "no hay ninguna función «pregunatr» en la app; ¿quisiste decir «preguntar»?");

        let mut r: Relaciones<2, 4> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        r.opcion("Insertar", "", "hay_cosas_raras", "insertar").unwrap();
        let err = Director::cargar(&r, &app(), &mut ts).err().unwrap();
        assert_eq!(texto(err), "no hay ninguna condición «hay_cosas_raras» en la app; agregá la condición a la app o corregí el nombre");

        let mut r: Relaciones<2, 4> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("Ia"), "").unwrap();
        let err = Director::cargar(&r, &app(), &mut ts).err().unwrap();
        assert_eq!(texto(err), "no hay ningún panel «Ia» en la app; ¿quisiste decir «IA»?");
    }

    #[test]
    fn si_las_opciones_no_entran_lo_dice_con_cuantas_sobran() {
        let mut r: Relaciones<1, 128> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        for _ in 0..40 {
            r.opcion("Una opción", "", "", "").unwrap();
        }
        let mut ts = tensores();
        let err = Director::cargar(&r, &app(), &mut ts).err().unwrap();
        // Hasta el pie del panel (1000 - 8) menos los márgenes, de a 30: 32 opciones.
        assert_eq!((err.tipo, err.tiene, err.entran), (TipoError::NoEntra, 40, 32));
        assert_eq!(texto(err), "la caja del panel «IA» tiene 40 opciones y entran 32; agrandá el panel o sacá 8");
    }

    #[test]
    fn faltan_tensores() {
        let r = ia();
        let mut ts: [TensorWidget; 0] = [];
        let err = Director::cargar(&r, &app(), &mut ts).err().unwrap();
        assert_eq!(texto(err), "hay 1 widgets y diste lugar para 0; da más lugar (bytes_memoria)");
        assert_eq!(bytes_memoria(128), 128 * core::mem::size_of::<TensorWidget>());
        assert!(bytes_memoria(128) < 512 * 1024, "128 widgets entran en medio MB");
    }

    #[test]
    fn al_mover_el_panel_la_caja_va_con_el() {
        let r = ia();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        d.poner_panel("IA", [q(0), q(500), q(800), q(500)]).unwrap();
        let [x, y, w, _] = d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        assert_eq!((x + w, y), (800 - 8, 508));
        assert_eq!(d.tensor(0).unwrap().rect(Dir::c0(c0::LLAMADA_X))[0], q(800 - 24));
        // Un panel bajo, abajo de la pantalla: la caja sube por encima de él (como la original).
        d.poner_panel("IA", [q(0), q(900), q(800), q(30)]).unwrap();
        assert_eq!(d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X))[1], q(930 - 8 - 102));
        d.poner_panel("IA", [q(0), q(500), q(800), q(500)]).unwrap();
        // Pegado arriba de la pantalla ya no tiene adónde subir: lo dice y la caja queda donde
        // estaba.
        let err = d.poner_panel("IA", [q(0), q(0), q(800), q(50)]).err().unwrap();
        assert_eq!(err.tipo, TipoError::NoEntra);
        let [x, y, w, _] = d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        assert_eq!((x + w, y), (800 - 8, 508));
    }

    #[test]
    fn los_cambios_se_toman_una_vez_por_matriz() {
        let r = ia();
        let mut ts = tensores();
        let mut d = Director::cargar(&r, &app(), &mut ts).unwrap();
        assert_ne!(d.tomar_cambios(0) & 1, 0, "cargar escribió la matriz 0");
        assert_eq!(d.tomar_cambios(0), 0, "ya se tomaron");
        d.vuelta(&Entrada::en(990, 700, Suceso::Movio), 0);
        let (cx, cy) = centro(&d, 0, 0);
        d.vuelta(&Entrada::en(cx, cy, Suceso::Movio), 0);
        assert_ne!(d.tomar_cambios(0) & (1 << capa::RESALTADO), 0, "el resaltado cambió de lugar");
        assert_eq!(d.tomar_cambios(9), 0);
    }

    #[test]
    fn mismo_mapa_mismas_entradas_mismo_resultado() {
        let r = ia();
        let pasos = [(990, 700, Suceso::Movio, 0), (900, 625, Suceso::Movio, 0), (900, 685, Suceso::Clic, HAY_CODIGO), (10, 10, Suceso::Tecla(codigo::ESC), 0)];
        let (mut ta, mut tb) = (tensores(), tensores());
        let mut a = Director::cargar(&r, &app(), &mut ta).unwrap();
        let mut b = Director::cargar(&r, &app(), &mut tb).unwrap();
        for (x, y, s, c) in pasos {
            assert_eq!(a.vuelta(&Entrada::en(x, y, s), c), b.vuelta(&Entrada::en(x, y, s), c));
        }
        assert_eq!(a.tensor(0), b.tensor(0));
        assert_eq!(a.tensor(0).unwrap().entero(c0::MARCADO), SIN_RENGLON);
    }

    #[test]
    fn la_distancia_entre_nombres() {
        assert_eq!(distancia(b"guardar", b"guradar"), Some(2));
        assert_eq!(distancia(b"", b"abc"), Some(3));
        assert_eq!(parecido("guradar", &["guardar", "abrir"]), Some("guardar"));
        assert_eq!(parecido("xyz", &["guardar"]), None);
    }
}
