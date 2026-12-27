//! Panel Trayectorias: la barra de botones y
//! el árbol del grupo de máquina, con sus grupos y operaciones.
//!
//! ```text
//!  [✓✓][✓✗][↻][↻✗][~][▣][G1][👁][↑][↓][▶][⤒][⤓][⧉][🗑]
//!  ▣ Grupo de máquina-1
//!     ⚙ Propiedades - Fresadora
//!        Archivos · Herramientas · Stock
//!     ▭ Grupo de trayectorias-1
//!        ✓ 1 - Vaciado - [Cero: Arriba · G54] - [Plano herr.: Arriba] - Rebaje prof. 6
//!        ✗ 2 - Contorno exterior - …                     (sucia)
//!     ▶──────────────  (flecha de inserción)
//! ```
//!
//! El panel no guarda operaciones: las lee del gestor. Solo guarda lo elegido
//! (varias a la vez) y el grupo que se renombra; lo que se pide vuelve como una
//! `AccionTray`.
//!
//! Es del catálogo: una tabla con la barra, sus 18 botones (cada uno con su ayuda) y el árbol.
//! Este módulo ubica cada fila (la capa 0: la barra se parte en renglones según el ancho), le
//! da al árbol las filas que se ven y, al dibujar, el texto, el ícono, la nota y si va
//! resaltada cada una (las operaciones elegidas). La flecha de inserción es una fila más: su
//! dibujo (la flecha roja y la raya) lo hace la app en el lugar del ícono.

use crate::config::TextoFijo;
use crate::dialogo_operacion::Pagina;
use crate::gestor::{GrupoMaquina, MAX_GRUPOS, MAX_OPS};
use crate::iconos::{self as ic, Ico};
use bus::Evento;
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_catalogo::{aviso, widget};
use rustgraph_interfaz::arbol::Marca;
use rustgraph_interfaz::capas::{dibujar_todos_con, Renglones};
use rustgraph_interfaz::{solo_lineas, LineasFijas};
use rustgraph_logica::arbol::{FilaArbol, SANGRIA};
use rustgraph_logica::lista as li;
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, TensorWidget};
use rustgraph_render::{Rgb, Surface};

const LADO_BOTON: i32 = 26;

/// Lo que el panel le pide a la app.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionTray {
    /// Regenerar las elegidas (o todas si no hay ninguna) / solo las sucias.
    Regenerar { solo_sucias: bool },
    Backplot,
    Verificar,
    Post,
    AlternarVisibles,
    FlechaArriba,
    FlechaAbajo,
    FlechaAqui,
    Subir,
    Bajar,
    CopiarDespues,
    Borrar,
    /// Que las elegidas entren o no al programa (Toggle posting).
    AlternarActivas,
    /// Bloquear o desbloquear las elegidas.
    AlternarBloqueadas,
    /// Grupo de trayectorias nuevo.
    GrupoNuevo,
    /// Ordenar cada grupo por herramienta (cambiar menos).
    OrdenarPorHerramienta,
    /// Propiedades del grupo de máquina: 0 archivos, 1 herramientas, 2 stock.
    Propiedades(u8),
    /// Abrir el diálogo de la operación en una página.
    Editar(u8, Pagina),
    /// Nombre nuevo del grupo de trayectorias.
    Renombrar(u8, TextoFijo<32>),
}

/// Los botones de la barra: (ícono, ayuda, qué hacen). `None` = lo resuelve el panel.
const BOTONES: [(Ico, &str, Option<AccionTray>); 19] = [
    (ic::ELEGIR_TODAS, "Elegir todas las operaciones", None),
    (ic::ELEGIR_SUCIAS, "Elegir las operaciones sucias", None),
    (ic::REGENERAR, "Regenerar las elegidas (o todas)", Some(AccionTray::Regenerar { solo_sucias: false })),
    (ic::REGENERAR_SUCIAS, "Regenerar las sucias", Some(AccionTray::Regenerar { solo_sucias: true })),
    (ic::BACKPLOT, "Backplot: ver el recorrido de las elegidas", Some(AccionTray::Backplot)),
    (ic::VERIFICAR, "Verify: simular con material las elegidas", Some(AccionTray::Verificar)),
    (ic::POST, "Post: el G-code de las elegidas", Some(AccionTray::Post)),
    (ic::VER_TRAYECTORIAS, "Mostrar u ocultar las trayectorias de las elegidas (Alt+T)", Some(AccionTray::AlternarVisibles)),
    (ic::FLECHA_ARRIBA, "Flecha de inserción: un lugar arriba", Some(AccionTray::FlechaArriba)),
    (ic::FLECHA_ABAJO, "Flecha de inserción: un lugar abajo", Some(AccionTray::FlechaAbajo)),
    (ic::FLECHA_AQUI, "Flecha de inserción: después de lo elegido", Some(AccionTray::FlechaAqui)),
    (ic::SUBIR, "Subir la operación elegida", Some(AccionTray::Subir)),
    (ic::BAJAR, "Bajar la operación elegida", Some(AccionTray::Bajar)),
    (ic::COPIAR, "Copiar la operación elegida después", Some(AccionTray::CopiarDespues)),
    (ic::BORRAR, "Borrar las elegidas", Some(AccionTray::Borrar)),
    (ic::CANCELAR, "Que las elegidas entren o no al programa", Some(AccionTray::AlternarActivas)),
    (ic::FIJAR, "Bloquear o desbloquear las elegidas", Some(AccionTray::AlternarBloqueadas)),
    (ic::GRUPO, "Grupo de trayectorias nuevo (lo próximo entra ahí)", Some(AccionTray::GrupoNuevo)),
    (ic::ORDENAR, "Ordenar por herramienta: cambiar menos (lo de una capa sigue en su orden)", Some(AccionTray::OrdenarPorHerramienta)),
];

/// Una fila del árbol.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Fila {
    Maquina,
    Propiedades,
    /// 0 archivos, 1 herramientas, 2 stock.
    Seccion(u8),
    Grupo(u8),
    Op(u8),
    /// Hijo de la operación elegida (sola): 0 parámetros, 1 herramienta, 2 geometría.
    Hijo(u8, u8),
    /// La flecha de inserción (va entre filas).
    Flecha,
}

/// Las filas del árbol, como mucho: la máquina, sus propiedades y sus tres secciones, cada
/// grupo, cada operación (una sola desplegada, con sus tres hijos) y la flecha.
pub const MAX_FILAS: usize = 5 + MAX_GRUPOS + MAX_OPS + 3 + 1;

const N_BOTONES: usize = BOTONES.len();

/// Las filas de la tabla: la barra, sus botones y el árbol.
mod fila {
    pub const BARRA: u8 = 0;
    pub const BOTON: u8 = 1;
    pub const ARBOL: u8 = BOTON + super::N_BOTONES as u8;
}

/// Los tensores que toma el panel de la reserva de `main`.
pub const TENSORES: usize = 2 + N_BOTONES;

/// La función de cada botón (`b0`, `b1`…) y la del árbol (un clic en una fila).
static FUNCIONES: [&str; N_BOTONES + 1] = ["b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9", "b10", "b11", "b12", "b13", "b14", "b15", "b16", "b17", "b18", "fila"];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Lugar de partida de cada fila (el panel la ubica después).
const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

const fn tabla() -> Relaciones<TENSORES, 0> {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::HERRAMIENTAS, "", CERO, ""));
    let mut k = 0;
    while k < N_BOTONES {
        declarar(r.agregar(widget::HERRAMIENTA, "", CERO, FUNCIONES[k]));
        declarar(r.ayuda(BOTONES[k].1));
        k += 1;
    }
    // Cada clic en una fila es un pedido (no hay carpetas: el árbol lo arma lo elegido).
    declarar(r.agregar(widget::ARBOL, "", CERO, "fila"));
    declarar(r.al(aviso::ABRIR, "fila"));
    declarar(r.un_clic());
    r
}

static TABLA: Relaciones<TENSORES, 0> = tabla();

/// El campo del nombre de un grupo, declarado (del catálogo: lo lleva el director).
static DECLARADOS: Relaciones<1, 0> = solo_lineas();
const NOMBRE: u8 = 0;

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w as i64), q(r.h as i64)]
}

pub struct PanelTrayectorias<'a> {
    /// Bit i = la operación i está elegida.
    pub elegidas: u32,
    /// El grupo cuyo nombre se está escribiendo (segundo clic sobre el grupo elegido).
    renombrando: Option<u8>,
    campo: LineasFijas<1>,
    /// El grupo elegido con el último clic (para el segundo clic).
    grupo_elegido: Option<u8>,
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
    /// Dónde se ubicaron las filas la última vez.
    area: Rect,
    /// Las filas que se ven en el árbol, en orden, con su nivel.
    filas: [(Fila, u8); MAX_FILAS],
    n: usize,
    /// Dónde quedó el puntero (la rueda no lo trae).
    raton: Point2D,
}

impl<'a> PanelTrayectorias<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija y la prueban las pruebas): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &[], textos: &[], paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el panel de trayectorias no se pudo cargar: {t}")
            }
        };
        Self { elegidas: 0, renombrando: None, campo: LineasFijas::cargar(&DECLARADOS), grupo_elegido: None, d, area: Rect::new(0, 0, 0, 0), filas: [(Fila::Maquina, 0); MAX_FILAS], n: 0, raton: Point2D::new(0, 0) }
    }

    /// La operación que se despliega: la elegida, si es una sola.
    fn expandida(&self) -> Option<usize> {
        (self.elegidas.count_ones() == 1).then(|| self.elegidas.trailing_zeros() as usize)
    }

    /// Las filas en orden: la máquina, sus propiedades, y cada grupo con sus
    /// operaciones (en el orden del gestor); la flecha donde corresponde.
    fn filas(g: &GrupoMaquina, exp: Option<usize>, mut f: impl FnMut(Fila, u8)) {
        f(Fila::Maquina, 0);
        f(Fila::Propiedades, 1);
        for s in 0..3 {
            f(Fila::Seccion(s), 2);
        }
        let mut flecha_puesta = false;
        for (k, _) in g.grupos().iter().enumerate() {
            f(Fila::Grupo(k as u8), 1);
            for (i, o) in g.ops().iter().enumerate() {
                if o.grupo as usize != k {
                    continue;
                }
                if !flecha_puesta && g.insercion == i {
                    f(Fila::Flecha, 2);
                    flecha_puesta = true;
                }
                f(Fila::Op(i as u8), 2);
                if exp == Some(i) {
                    for h in 0..3 {
                        f(Fila::Hijo(i as u8, h), 3);
                    }
                }
            }
        }
        if !flecha_puesta {
            f(Fila::Flecha, 2);
        }
    }

    /// Botones por renglón de la barra.
    fn columnas(area: Rect) -> usize {
        ((area.w as i32 - 8) / (LADO_BOTON + 2)).max(1) as usize
    }

    fn alto_barra(area: Rect) -> i32 {
        let renglones = N_BOTONES.div_ceil(Self::columnas(area)) as i32;
        renglones * (LADO_BOTON + 2) + 6
    }

    fn rect_boton(area: Rect, b: usize) -> Rect {
        let c = Self::columnas(area);
        let (fila, col) = ((b / c) as i32, (b % c) as i32);
        Rect::new(area.x + 4 + col * (LADO_BOTON + 2), area.y + 4 + fila * (LADO_BOTON + 2), LADO_BOTON as u32, LADO_BOTON as u32)
    }

    fn rect_arbol(area: Rect) -> Rect {
        let barra = Self::alto_barra(area);
        Rect::new(area.x + 2, area.y + barra, area.w.saturating_sub(4), (area.h as i32 - barra - 4).max(0) as u32)
    }

    /// La capa 0 de cada fila: la barra arriba (partida en renglones según el ancho), sus
    /// botones y el árbol en lo que queda. Solo si cambió el lugar.
    fn ubicar(&mut self, area: Rect) {
        if area == self.area {
            return;
        }
        self.area = area;
        let barra = Self::alto_barra(area);
        let _ = self.d.poner_lugar(fila::BARRA, lugar(Rect::new(area.x, area.y, area.w, (barra - 2).max(0) as u32)));
        for b in 0..N_BOTONES {
            let _ = self.d.poner_lugar(fila::BOTON + b as u8, lugar(Self::rect_boton(area, b)));
        }
        let _ = self.d.poner_lugar(fila::ARBOL, lugar(Self::rect_arbol(area)));
    }

    /// Le da al árbol las filas que se ven, leídas del gestor y de lo elegido. Lo elegido lo
    /// lleva el panel (pueden ser varias): el árbol queda sin elegida.
    fn sincronizar(&mut self, g: &GrupoMaquina) {
        let mut filas = [FilaArbol::nueva(0, false, false); MAX_FILAS];
        let mut n = 0;
        let exp = self.expandida();
        let lista = &mut self.filas;
        Self::filas(g, exp, |f, nivel| {
            if n < MAX_FILAS {
                lista[n] = (f, nivel);
                filas[n] = FilaArbol::nueva(nivel, false, false);
                n += 1;
            }
        });
        self.n = n;
        // Son a lo sumo MAX_FILAS, de nivel 3 como mucho, y la fila es un árbol: no falla.
        let r = self.d.poner_filas(fila::ARBOL, &filas[..n], None);
        debug_assert!(r.is_ok(), "las filas entran en el árbol");
    }

    /// El lugar de la fila `k` del árbol, si se ve.
    fn rect_fila(&self, k: usize) -> Option<Rect> {
        let t = self.d.tensor(fila::ARBOL)?;
        let [x, y, w, _] = li::area(t);
        let (desde, alto) = (li::desde(t), li::alto_fila(t));
        let k = k as i64;
        (k >= desde && k < desde + li::visibles(t) && k < li::cuantas(t)).then(|| Rect::new(x as i32, (y + (k - desde) * alto) as i32, w.max(0) as u32, alto as u32))
    }

    /// La fila bajo el punto `p`.
    fn fila_en(&self, p: Point2D) -> Option<Fila> {
        (0..self.n).find(|&k| self.rect_fila(k).is_some_and(|r| r.contains(p))).map(|k| self.filas[k].0)
    }

    /// Lo que se ve de cada fila: encima, hundida, la marcada del árbol y desde dónde se ve
    /// (para pedir dibujar solo si cambió).
    fn foto(&self) -> u64 {
        let visto = estado::ENCIMA | estado::PRESIONADO;
        (0..TENSORES as u8).fold(0u64, |h, e| {
            let b = self.d.tensor(e).map_or(0, |t| (t.bits(c0::ESTADO) & visto) as u64 ^ (t.entero(c0::MARCADO) as u64) << 8 ^ (li::desde(t) as u64) << 32);
            h.rotate_left(5) ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        })
    }

    /// La primera operación elegida.
    pub fn primera(&self, g: &GrupoMaquina) -> Option<usize> {
        (0..g.ops().len()).find(|&i| self.elegidas >> i & 1 == 1)
    }

    /// Deja solo bits de operaciones que existen.
    pub fn acotar(&mut self, n_ops: usize) {
        if n_ops < MAX_OPS {
            self.elegidas &= (1u32 << n_ops) - 1;
        }
    }

    /// ¿Se está escribiendo el nombre de un grupo? (el teclado es del panel).
    pub const fn renombrando(&self) -> bool {
        self.renombrando.is_some()
    }

    /// Termina de renombrar: Enter (o un clic afuera) confirma, Esc deja el nombre.
    fn terminar_nombre(&mut self, confirmar: bool) -> Option<AccionTray> {
        let k = self.renombrando.take()?;
        self.campo.enfocar(None);
        confirmar.then(|| AccionTray::Renombrar(k, TextoFijo::de(self.campo.campo(NOMBRE).texto())))
    }

    /// Deja de escribir el nombre sin cambiarlo (el panel se ocultó).
    pub fn cancelar_nombre(&mut self) {
        let _ = self.terminar_nombre(false);
    }

    /// Una tecla mientras se escribe el nombre de un grupo.
    pub fn tecla(&mut self, k: u32, t: &Teclado) -> (bool, Option<AccionTray>) {
        match k {
            codigo::ENTER | codigo::KP_ENTER => (true, self.terminar_nombre(true)),
            codigo::ESC => (true, self.terminar_nombre(false)),
            _ => (self.campo.tecla(NOMBRE, k, t), None),
        }
    }

    /// Atiende un evento del panel. Devuelve (hay que redibujar, lo que se pide).
    pub fn procesar(&mut self, ev: &Evento, area: Rect, g: &GrupoMaquina, sucias: &[bool], ctrl: bool) -> (bool, Option<AccionTray>) {
        self.ubicar(area);
        self.sincronizar(g);
        if let (Evento::MouseClick(p), Some(k)) = (*ev, self.renombrando) {
            // Un clic en el campo es del campo; afuera, confirma el nombre.
            if self.fila_en(p) == Some(Fila::Grupo(k)) {
                return (false, None);
            }
            return (true, self.terminar_nombre(true));
        }
        let p = match *ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => {
                self.raton = p;
                p
            }
            _ => self.raton,
        };
        let antes = self.foto();
        let s = self.d.vuelta(&Entrada::de_evento(ev, p), 0);
        let (mut eligio, mut accion, mut tocada) = (false, None, None);
        for &f in s.funciones() {
            match f as usize {
                0 => {
                    self.elegidas = if g.ops().len() >= 32 { u32::MAX } else { (1u32 << g.ops().len()) - 1 };
                    eligio = true;
                }
                1 => {
                    self.elegidas = 0;
                    for (i, &s) in sucias.iter().enumerate().take(g.ops().len()) {
                        if s {
                            self.elegidas |= 1 << i;
                        }
                    }
                    eligio = true;
                }
                b if b < N_BOTONES => accion = BOTONES[b].2,
                _ => tocada = self.d.elegido(fila::ARBOL).filter(|&k| k < self.n).map(|k| self.filas[k].0),
            }
        }
        if matches!(ev, Evento::MouseClick(_)) {
            match tocada {
                Some(Fila::Grupo(k)) if !ctrl && self.grupo_elegido == Some(k) => {
                    // Segundo clic sobre el grupo elegido: escribir el nombre.
                    self.renombrando = Some(k);
                    self.campo.poner(NOMBRE, g.grupos()[k as usize].como_str());
                    self.campo.enfocar(Some(NOMBRE));
                    self.sincronizar(g);
                    return (true, None);
                }
                Some(Fila::Grupo(k)) => self.grupo_elegido = Some(k),
                _ => self.grupo_elegido = None,
            }
        }
        match tocada {
            Some(Fila::Op(i)) => {
                let bit = 1u32 << i;
                self.elegidas = if ctrl { self.elegidas ^ bit } else { bit };
                eligio = true;
            }
            Some(Fila::Grupo(k)) => {
                // Elegir el grupo = elegir sus operaciones.
                let mut m = 0;
                for (i, o) in g.ops().iter().enumerate() {
                    if o.grupo == k {
                        m |= 1 << i;
                    }
                }
                self.elegidas = if ctrl { self.elegidas | m } else { m };
                eligio = true;
            }
            Some(Fila::Seccion(s)) => accion = Some(AccionTray::Propiedades(s)),
            Some(Fila::Hijo(i, h)) => accion = Some(AccionTray::Editar(i, [Pagina::Corte, Pagina::Herramienta, Pagina::Geometria][h.min(2) as usize])),
            _ => {}
        }
        // Lo elegido cambia las filas (la operación sola se despliega).
        self.sincronizar(g);
        (eligio || accion.is_some() || antes != self.foto(), accion)
    }

    /// Lo dibuja en `area`: las piezas del catálogo con lo que da el panel de cada fila, y el
    /// campo del nombre encima del grupo que se renombra.
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, g: &GrupoMaquina, sucias: &[bool]) {
        self.ubicar(area);
        self.sincronizar(g);
        let derecha = Self::rect_arbol(area).right() as i32;
        let mut dib = DibujoTray { filas: &self.filas[..self.n], textos: core::array::from_fn(|_| TextoFijo::vacio()), notas: core::array::from_fn(|_| TextoFijo::vacio()), colores: [p.texto; MAX_FILAS], sucias, elegidas: self.elegidas, p, derecha };
        let apagado = mezclar(p.texto_tenue, p.vista, 140);
        for (k, &(f, _)) in self.filas[..self.n].iter().enumerate() {
            let (t, n) = (&mut dib.textos[k], &mut dib.notas[k]);
            dib.colores[k] = match f {
                Fila::Maquina => {
                    t.agregar("Grupo de máquina-1");
                    p.texto
                }
                Fila::Propiedades => {
                    t.agregar("Propiedades - ");
                    t.agregar(g.nombre_maquina.como_str());
                    p.texto
                }
                Fila::Seccion(sec) => {
                    t.agregar(["Archivos", "Herramientas", "Stock"][sec.min(2) as usize]);
                    p.texto_tenue
                }
                Fila::Grupo(k) => {
                    // El que se renombra lo tapa el campo.
                    if self.renombrando != Some(k) {
                        t.agregar(g.grupos()[k as usize].como_str());
                    }
                    p.texto
                }
                Fila::Op(i) => {
                    let o = &g.ops()[i as usize];
                    *t = g.titulo(i as usize);
                    if o.huerfana {
                        n.agregar("sin origen ");
                    }
                    if !o.visible {
                        n.agregar("oculta ");
                    }
                    if o.bloqueada {
                        n.agregar("bloqueada");
                    }
                    let largo = n.como_str().trim_end().len();
                    let mut corto: TextoFijo<32> = TextoFijo::vacio();
                    corto.agregar(&n.como_str()[..largo]);
                    *n = corto;
                    if !o.op.activa || o.huerfana { apagado } else { p.texto }
                }
                Fila::Hijo(i, h) => {
                    match h {
                        0 => t.agregar("Parámetros"),
                        1 => {
                            let _ = core::fmt::Write::write_fmt(t, format_args!("Herramienta T{}", g.ops()[i as usize].op.herramienta));
                        }
                        _ => {
                            t.agregar("Geometría - ");
                            t.agregar(g.ops()[i as usize].op.capa.como_str());
                        }
                    }
                    p.texto_tenue
                }
                Fila::Flecha => p.texto,
            };
        }
        dibujar_todos_con(s, p, &self.d, &[], &dib);
        if let Some(k) = self.renombrando {
            let fila = self.filas[..self.n].iter().position(|f| f.0 == Fila::Grupo(k));
            if let Some(r) = fila.and_then(|i| self.rect_fila(i).map(|r| (r, self.filas[i].1))) {
                let (r, nivel) = r;
                // Donde va el texto de la fila (lo que corre el árbol: la sangría, el lugar del
                // triángulo y el del ícono), dos píxeles antes.
                let x = r.x + (nivel as i32 + 1) * SANGRIA as i32 + 18;
                let c = Rect::new(x, r.y, (r.right() as i32 - x - 4).max(40) as u32, r.h);
                self.campo.dibujar_en(s, p, NOMBRE, c, "");
            }
        }
    }
}

/// Lo que da el panel al dibujar: el ícono de cada botón, y de cada fila del árbol su texto,
/// su color, su ícono, su nota y si va resaltada.
struct DibujoTray<'p> {
    filas: &'p [(Fila, u8)],
    textos: [TextoFijo<128>; MAX_FILAS],
    notas: [TextoFijo<32>; MAX_FILAS],
    colores: [Rgb; MAX_FILAS],
    sucias: &'p [bool],
    elegidas: u32,
    p: &'p Paleta,
    /// El borde derecho del árbol (hasta ahí va la raya de la flecha).
    derecha: i32,
}

impl DibujoTray<'_> {
    fn op(&self, k: usize) -> Option<u8> {
        match self.filas.get(k) {
            Some(&(Fila::Op(i), _)) => Some(i),
            _ => None,
        }
    }
}

impl Renglones for DibujoTray<'_> {
    fn texto(&self, e: u8, k: usize) -> &str {
        if e == fila::ARBOL { self.textos.get(k).map_or("", |t| t.como_str()) } else { "" }
    }
    fn marca(&self, _e: u8, k: usize) -> Marca {
        Marca { letra: '\0', color: self.colores.get(k).copied() }
    }
    fn resaltada(&self, e: u8, k: usize) -> bool {
        e == fila::ARBOL && self.op(k).is_some_and(|i| self.elegidas >> i & 1 == 1)
    }
    fn icono_de_la_app(&self, e: u8, _k: usize) -> bool {
        e == fila::ARBOL
    }
    fn nota(&self, e: u8, k: usize) -> &str {
        if e == fila::ARBOL { self.notas.get(k).map_or("", |t| t.como_str()) } else { "" }
    }
    fn dibujar_icono(&self, e: u8, k: usize, s: &Surface, cx: i32, cy: i32, lado: u32, base: Rgb, acento: Rgb) {
        let b = (e as usize).wrapping_sub(fila::BOTON as usize);
        if b < N_BOTONES {
            BOTONES[b].0.dibujar(s, cx, cy, lado, base, acento);
            return;
        }
        let p = self.p;
        let rojo = p.destructivo;
        let verde = Rgb::new(80, 190, 110);
        let Some(&(f, _)) = self.filas.get(k) else { return };
        let (ico, lado, color): (Ico, u32, Rgb) = match f {
            Fila::Maquina => (ic::MAQUINA, 16, p.texto),
            Fila::Propiedades => (ic::AJUSTES, 16, p.texto),
            Fila::Seccion(sec) => ([ic::ABRIR, ic::HERRAMIENTAS, ic::CUERPO][sec.min(2) as usize], 14, p.texto_tenue),
            Fila::Grupo(_) => (ic::GRUPO, 16, p.texto),
            Fila::Op(i) => {
                // Cruz roja = sucia; tilde verde = elegida.
                let i = i as usize;
                if self.sucias.get(i).copied().unwrap_or(false) {
                    ic::CANCELAR.dibujar(s, cx, cy, 14, rojo, rojo);
                } else if self.elegidas >> i & 1 == 1 {
                    ic::ACEPTAR.dibujar(s, cx, cy, 14, verde, verde);
                } else {
                    ic::TRAYECTORIAS.dibujar(s, cx, cy, 14, p.texto_tenue, acento);
                }
                return;
            }
            Fila::Hijo(_, h) => ([ic::AJUSTES, ic::HERRAMIENTAS, ic::CUERPO][h.min(2) as usize], 14, p.texto_tenue),
            Fila::Flecha => {
                // La flecha roja: dónde entra la próxima operación.
                let x = cx - 8;
                for d in 0..6 {
                    s.fill_rect(Rect::new(x + d, cy - 5 + d, 1, (11 - 2 * d) as u32), rojo);
                }
                s.fill_rect(Rect::new(x + 8, cy, (self.derecha - x - 14).max(0) as u32, 1), rojo);
                return;
            }
        };
        ico.dibujar(s, cx, cy, lado, color, acento);
    }
}

#[cfg(test)]
impl PanelTrayectorias<'_> {
    /// Centro de la fila `f`, con las filas de lo elegido ahora (pruebas: lo ubicó el último
    /// dibujo o evento).
    fn centro(&self, g: &GrupoMaquina, f: Fila) -> Option<Point2D> {
        let mut k = 0;
        let mut r = None;
        Self::filas(g, self.expandida(), |x, _| {
            if x == f {
                r = Some(k);
            }
            k += 1;
        });
        self.rect_fila(r?).map(|x| x.centro())
    }

    /// Centro de la fila de la operación `i` (pruebas).
    pub fn centro_op(&self, _area: Rect, g: &GrupoMaquina, i: usize) -> Option<Point2D> {
        self.centro(g, Fila::Op(i as u8))
    }

    /// Centro de la fila del grupo `k` (pruebas).
    pub fn centro_grupo(&self, _area: Rect, g: &GrupoMaquina, k: usize) -> Option<Point2D> {
        self.centro(g, Fila::Grupo(k as u8))
    }

    /// Centro del hijo `h` de la operación desplegada (pruebas).
    pub fn centro_hijo(&self, _area: Rect, g: &GrupoMaquina, i: usize, h: u8) -> Option<Point2D> {
        self.centro(g, Fila::Hijo(i as u8, h))
    }

    /// Centro del botón `b` de la barra (pruebas).
    pub fn centro_boton(area: Rect, b: usize) -> Point2D {
        Self::rect_boton(area, b).centro()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diseno::{FuenteMaquinado, Mecanizado};
    use crate::gestor::{propuesta_de, TipoMaquina};
    use cam_biblioteca::biblioteca::Biblioteca;
    use cam_biblioteca::proceso::Proceso;
    use motor::q64::Q64;

    fn gestor() -> GrupoMaquina {
        let b = Biblioteca::de_fabrica();
        let f = |k: u16, capa: &str, m: Mecanizado| propuesta_de(&FuenteMaquinado { trama: None, hoja: 3, k, capa: TextoFijo::de(capa), mecanizado: m, herr: 0, nombre: TextoFijo::de(capa) }, &b);
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        g.sincronizar(&[f(0, "PIEZA", Mecanizado::Exterior), f(1, "CORTE 5", Mecanizado::Vaciado(Q64::de_entero(5)))], &b).unwrap();
        g
    }

    fn panel() -> PanelTrayectorias<'static> {
        PanelTrayectorias::nuevo(crate::tests::reserva((0..TENSORES).map(|_| TensorWidget::nuevo()).collect()))
    }

    const AREA: Rect = Rect::new(0, 0, 300, 600);
    const SUCIAS: [bool; 2] = [false, true];

    fn ev(panel: &mut PanelTrayectorias, g: &GrupoMaquina, e: Evento, ctrl: bool) -> (bool, Option<AccionTray>) {
        panel.procesar(&e, AREA, g, &SUCIAS, ctrl)
    }

    /// Mover, apretar y soltar: lo que se pidió (el botón pide al soltar, la fila al apretar).
    fn clic(panel: &mut PanelTrayectorias, g: &GrupoMaquina, p: Point2D, ctrl: bool) -> Option<AccionTray> {
        ev(panel, g, Evento::MouseMove(p), ctrl);
        let a = ev(panel, g, Evento::MouseClick(p), ctrl).1;
        a.or(ev(panel, g, Evento::MouseSuelto(p), ctrl).1)
    }

    #[test]
    fn las_filas_y_la_flecha() {
        let g = gestor();
        let mut filas = std::vec::Vec::new();
        PanelTrayectorias::filas(&g, None, |f, _| filas.push(f));
        assert_eq!(filas, [Fila::Maquina, Fila::Propiedades, Fila::Seccion(0), Fila::Seccion(1), Fila::Seccion(2), Fila::Grupo(0), Fila::Op(0), Fila::Op(1), Fila::Flecha]);
        assert!(filas.len() <= MAX_FILAS);
    }

    #[test]
    fn clics_eligen_y_piden() {
        let g = gestor();
        let mut panel = panel();
        ev(&mut panel, &g, Evento::MouseMove(Point2D::new(-50, -50)), false);
        let p1 = panel.centro(&g, Fila::Op(1)).unwrap();
        clic(&mut panel, &g, p1, false);
        assert_eq!(panel.elegidas, 0b10);
        assert!(panel.centro(&g, Fila::Hijo(1, 0)).is_some(), "sola: se despliega");
        let p0 = panel.centro(&g, Fila::Op(0)).unwrap();
        clic(&mut panel, &g, p0, true);
        assert_eq!(panel.elegidas, 0b11, "Ctrl suma");
        clic(&mut panel, &g, p0, true);
        assert_eq!(panel.elegidas, 0b10, "y Ctrl saca");
        // Elegir todas y elegir las sucias (solo la 1).
        clic(&mut panel, &g, PanelTrayectorias::centro_boton(AREA, 0), false);
        assert_eq!(panel.elegidas, 0b11);
        clic(&mut panel, &g, PanelTrayectorias::centro_boton(AREA, 1), false);
        assert_eq!(panel.elegidas, 0b10);
        // Regenerar.
        assert_eq!(clic(&mut panel, &g, PanelTrayectorias::centro_boton(AREA, 2), false), Some(AccionTray::Regenerar { solo_sucias: false }));
        // El hijo pide su página; el stock, sus propiedades.
        let h = panel.centro(&g, Fila::Hijo(1, 1)).unwrap();
        assert_eq!(clic(&mut panel, &g, h, false), Some(AccionTray::Editar(1, Pagina::Herramienta)));
        let st = panel.centro(&g, Fila::Seccion(2)).unwrap();
        assert_eq!(clic(&mut panel, &g, st, false), Some(AccionTray::Propiedades(2)));
        // El grupo elige sus operaciones; el segundo clic abre su nombre y Esc lo deja.
        let pg = panel.centro(&g, Fila::Grupo(0)).unwrap();
        clic(&mut panel, &g, pg, false);
        assert_eq!((panel.elegidas, panel.renombrando()), (0b11, false));
        clic(&mut panel, &g, pg, false);
        assert!(panel.renombrando());
        assert_eq!(panel.tecla(codigo::ESC, &Teclado::nuevo(Default::default())), (true, None));
        assert!(!panel.renombrando());
    }

    #[test]
    fn la_rueda_corre_el_arbol_y_quieto_no_pide_dibujar() {
        let g = gestor();
        let mut panel = panel();
        // Bajo: entran pocas filas.
        let area = Rect::new(0, 0, 300, PanelTrayectorias::alto_barra(AREA) as u32 + 4 + 3 * rustgraph_logica::arbol::ALTO_FILA as u32);
        let e = |panel: &mut PanelTrayectorias, x: Evento| panel.procesar(&x, area, &g, &SUCIAS, false).0;
        let encima = PanelTrayectorias::centro_boton(area, 4);
        assert!(e(&mut panel, Evento::MouseMove(encima)), "encima de un botón: se marca");
        assert!(!e(&mut panel, Evento::MouseMove(encima)), "quieto: nada que dibujar");
        let abajo = PanelTrayectorias::rect_arbol(area).centro();
        e(&mut panel, Evento::MouseMove(abajo));
        assert!(panel.centro(&g, Fila::Maquina).is_some());
        assert!(e(&mut panel, Evento::Rueda(-1)), "la rueda corre");
        assert!(panel.centro(&g, Fila::Maquina).is_none(), "la primera ya no se ve");
        for _ in 0..5 {
            e(&mut panel, Evento::Rueda(-1));
        }
        assert!(panel.centro(&g, Fila::Flecha).is_some(), "hasta la última, sin pasarse");
        assert!(panel.centro(&g, Fila::Op(0)).is_some(), "las de arriba de ella también se ven");
    }

    #[test]
    fn se_dibuja_con_sus_marcas() {
        let g = gestor();
        let mut panel = panel();
        panel.elegidas = 0b01;
        let (ancho, alto) = (300u32, 600u32);
        let mut px = std::vec![0u32; (ancho * alto) as usize];
        // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
        let p = Paleta::oscura();
        panel.dibujar(&s, &p, AREA, &g, &SUCIAS);
        // La flecha de inserción: su raya roja llega casi al borde del árbol.
        let r = panel.rect_fila((0..panel.n).find(|&k| panel.filas[k].0 == Fila::Flecha).unwrap()).unwrap();
        let rojo = {
            let mut v = [0u32; 1];
            // SAFETY: un píxel, vivo mientras se usa la vista.
            let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
            s1.fill_rect(Rect::new(0, 0, 1, 1), p.destructivo);
            v[0]
        };
        let y = r.centro().y;
        assert_eq!(px[(y * ancho as i32 + r.right() as i32 - 20) as usize], rojo);
        if let Ok(d) = std::env::var("CAPTURAS") {
            rustgraph_png::guardar_surface_png(&format!("{d}/panel_trayectorias.png"), &s).ok();
        }
    }
}
