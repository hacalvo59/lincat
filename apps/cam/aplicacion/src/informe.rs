//! Informe de la simulación y hoja de setup: lo que el operario necesita al lado de la máquina.
//!
//! Lee el G-code como lo leería la máquina (no le cree al generador, como la simulación):
//!
//! - los totales: movimientos, tiempo (de corte y en rápido), distancias y el mínimo y el máximo
//!   en X, Y y Z de todo el recorrido y de lo que corta;
//! - el tiempo de cada operación: cada comentario solo en su renglón empieza una (menos el que
//!   anuncia un cambio de herramienta y los del encabezado: «generado por…», «MATERIAL…»,
//!   «CARA…»); las que no mueven nada no se cuentan;
//! - el tiempo de cada herramienta (`T… M6`), con sus datos del taller (Ø, porta);
//! - los agujeros: cada lugar donde corre un ciclo fijo (G73, G81…G86), con su fondo;
//! - y, si se verificó con el material, los choques y lo que quedó sin cortar.
//!
//! Todo va a una [`Hoja`] de texto, renglón por renglón, en la memoria que da `main`: la ventana
//! del informe la muestra y «Guardar hoja» la escribe tal cual. Si no entra, lo dice al final.

use crate::config::TextoFijo;
use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::gcode::Lineas;
use cam_biblioteca::simulacion::{ConfiguracionSimulacion, Simulador};
use cam_biblioteca::trayectoria::{Interprete, TipoMovimiento};
use core::fmt::Write;
use motor::q64::{Caja3, Punto3, Q64};

/// Operaciones y herramientas que se detallan (las de más se cuentan y se dice cuántas).
pub const MAX_SECCIONES: usize = 64;
pub const MAX_HERRAMIENTAS: usize = 32;
/// Lo que mide la hoja (los da `main`): bytes y renglones.
pub const HOJA_BYTES: usize = 128 * 1024;
pub const HOJA_RENGLONES: usize = 4096;

/// Una operación del programa: desde su comentario hasta el siguiente.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Seccion {
    pub nombre: TextoFijo<64>,
    /// Renglón del comentario.
    pub linea: u32,
    /// La herramienta con que empieza a moverse.
    pub t: Option<u32>,
    pub movimientos: u32,
    /// Segundos.
    pub tiempo: Q64,
}

/// Lo que trabajó una herramienta.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct UsoHerramienta {
    pub t: u32,
    /// Renglón de su primer cambio.
    pub linea: u32,
    /// Segundos.
    pub tiempo: Q64,
    /// Lo que cortó (mm, sin los rápidos).
    pub corte: Q64,
}

/// Un agujero: donde corre un ciclo fijo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Agujero {
    pub x: Q64,
    pub y: Q64,
    /// El fondo del ciclo (su Z).
    pub z: Q64,
    /// G73, G81…G86.
    pub ciclo: u8,
    pub t: Option<u32>,
    pub linea: u32,
}

/// Los totales del programa (una pasada).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Totales {
    pub movimientos: u32,
    /// Segundos.
    pub tiempo: Q64,
    pub tiempo_corte: Q64,
    pub tiempo_rapidos: Q64,
    /// mm.
    pub corte: Q64,
    pub rapidos: Q64,
    pub caja: Caja3,
    pub caja_corte: Caja3,
    pub secciones: [Option<Seccion>; MAX_SECCIONES],
    pub n_secciones: usize,
    /// Las que no entraron en la lista (su tiempo sigue en el total).
    pub secciones_fuera: u32,
    pub herramientas: [Option<UsoHerramienta>; MAX_HERRAMIENTAS],
    pub n_herramientas: usize,
    pub herramientas_fuera: u32,
    pub agujeros: u32,
    /// Lo del encabezado: «MATERIAL MDF 110 x 70 x 18», «CARA FRENTE…» y el origen (G54…).
    pub material: TextoFijo<80>,
    pub cara: TextoFijo<80>,
    pub origen: Option<u8>,
}

/// Lo que da la verificación con el material.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Verificacion {
    pub rapidos: u32,
    pub mordidas: u32,
    pub porta: u32,
    /// Movimientos que se meten en la sujeción (la morsa o las bridas).
    pub sujecion: u32,
    pub primera_linea: Option<u32>,
    /// Lo que quedó sin cortar: `None` si no había pieza para comparar.
    pub sobrante: Option<Sobrante>,
}

/// Material que quedó arriba de la pieza.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Sobrante {
    /// mm².
    pub area: Q64,
    /// Lo más alto que quedó por encima de la pieza (mm).
    pub alto: Q64,
}

/// La hoja de texto: los bytes y dónde empieza cada renglón (la memoria la da `main`).
pub struct Hoja<'a> {
    bytes: &'a mut [u8],
    n: usize,
    inicios: &'a mut [u32],
    renglones: usize,
    cortada: bool,
}

impl<'a> Hoja<'a> {
    pub fn nueva(bytes: &'a mut [u8], inicios: &'a mut [u32]) -> Self {
        Self { bytes, n: 0, inicios, renglones: 0, cortada: false }
    }

    pub fn vaciar(&mut self) {
        (self.n, self.renglones, self.cortada) = (0, 0, false);
    }

    /// Agrega un renglón. Si no entra, la hoja queda cortada (y lo dice su último renglón).
    pub fn renglon(&mut self, t: &str) {
        if self.cortada {
            return;
        }
        const AVISO: &str = "… La hoja no entra entera: faltan renglones.";
        // Siempre queda lugar para el aviso.
        let lugar = self.bytes.len().saturating_sub(AVISO.len() + 1);
        if self.renglones + 2 > self.inicios.len() || self.n + t.len() + 1 > lugar {
            self.cortada = true;
            self.poner(AVISO);
            return;
        }
        self.poner(t);
    }

    fn poner(&mut self, t: &str) {
        if self.renglones >= self.inicios.len() || self.n + t.len() + 1 > self.bytes.len() {
            return;
        }
        self.inicios[self.renglones] = self.n as u32;
        self.bytes[self.n..self.n + t.len()].copy_from_slice(t.as_bytes());
        self.n += t.len();
        self.bytes[self.n] = b'\n';
        self.n += 1;
        self.renglones += 1;
    }

    /// El texto entero (para guardarlo).
    pub fn texto(&self) -> &[u8] {
        &self.bytes[..self.n]
    }

    pub fn len(&self) -> usize {
        self.renglones
    }

    pub fn esta_vacia(&self) -> bool {
        self.renglones == 0
    }

    pub fn cortada(&self) -> bool {
        self.cortada
    }

    /// El renglón `k`, sin el salto.
    pub fn en(&self, k: usize) -> &str {
        if k >= self.renglones {
            return "";
        }
        let a = self.inicios[k] as usize;
        let b = if k + 1 < self.renglones { self.inicios[k + 1] as usize } else { self.n };
        core::str::from_utf8(&self.bytes[a..b.saturating_sub(1).max(a)]).unwrap_or("")
    }
}

/// ¿El renglón es solo un comentario? Devuelve lo de adentro.
fn comentario_solo(r: &str) -> Option<&str> {
    let r = r.trim();
    r.strip_prefix('(').and_then(|r| r.strip_suffix(')')).map(str::trim)
}

/// ¿El renglón cambia de herramienta (M6)?
fn es_cambio(r: &[u8]) -> bool {
    let mut l = Lineas::nuevo(r);
    matches!(l.next(), Some(Ok(l)) if l.codigos(b'M').any(|m| m == Q64::de_entero(6)))
}

/// Los comentarios que empiezan una operación, en orden: `f(renglón, nombre)`. También dice el
/// material, la cara y el origen del encabezado.
fn comentarios(texto: &[u8], t: &mut Totales, mut f: impl FnMut(u32, &str)) {
    let mut renglones = texto.split(|&b| b == b'\n').enumerate().peekable();
    while let Some((i, r)) = renglones.next() {
        let Ok(r) = core::str::from_utf8(r) else { continue };
        let Some(c) = comentario_solo(r) else {
            if t.origen.is_none() {
                if let Some(Ok(l)) = Lineas::nuevo(r.as_bytes()).next() {
                    t.origen = l.codigos(b'G').find_map(|g| (54..=59).find(|&n| g == Q64::de_entero(n)).map(|n| (n - 53) as u8));
                }
            }
            continue;
        };
        if let Some(m) = c.strip_prefix("MATERIAL ") {
            t.material = TextoFijo::de(m);
            continue;
        }
        if c.starts_with("CARA ") {
            t.cara = TextoFijo::de(c);
            continue;
        }
        if c.starts_with("generado por") || c.is_empty() {
            continue;
        }
        // El que anuncia el cambio de herramienta («T4 Broca 5») no es una operación.
        let siguiente = renglones.peek().map(|(_, s)| *s);
        if siguiente.is_some_and(es_cambio) {
            continue;
        }
        f(i as u32 + 1, c);
    }
}

/// Recorre los agujeros del programa (los lugares de los ciclos fijos), en orden.
pub fn agujeros(texto: &[u8], mut f: impl FnMut(Agujero)) {
    let (mut x, mut y, mut z) = (Q64::CERO, Q64::CERO, Q64::CERO);
    let mut incremental = false;
    let mut ciclo: Option<u8> = None;
    let (mut pedida, mut t): (Option<u32>, Option<u32>) = (None, None);
    for l in Lineas::nuevo(texto) {
        let Ok(l) = l else { break };
        if let Some(v) = l.valor(b'T') {
            pedida = u32::try_from(v.piso()).ok();
        }
        if l.codigos(b'M').any(|m| m == Q64::de_entero(6)) {
            t = pedida;
        }
        let mut empieza = false;
        for g in l.codigos(b'G') {
            // Solo los enteros (G73, no G73.1).
            if g != Q64::de_entero(g.piso()) {
                continue;
            }
            match g.piso() {
                90 => incremental = false,
                91 => incremental = true,
                // G80 y los movimientos comunes cortan el ciclo.
                0..=3 | 80 => ciclo = None,
                n @ (73 | 81..=86) => {
                    ciclo = Some(n as u8);
                    empieza = true;
                }
                _ => {}
            }
        }
        let mover = |actual: Q64, v: Option<Q64>| v.map_or(actual, |v| if incremental { actual + v } else { v });
        let hay_xy = l.valor(b'X').is_some() || l.valor(b'Y').is_some();
        x = mover(x, l.valor(b'X'));
        y = mover(y, l.valor(b'Y'));
        if ciclo.is_some() {
            if let Some(v) = l.valor(b'Z') {
                z = if incremental { z + v } else { v };
            }
        } else {
            z = mover(z, l.valor(b'Z'));
        }
        if let Some(c) = ciclo {
            if empieza || hay_xy {
                f(Agujero { x, y, z, ciclo: c, t, linea: l.numero_linea });
            }
        }
    }
}

/// Los totales del programa. `radios`: la tabla de compensación (D0, D1, …). Un programa con
/// un error se cuenta hasta el error y lo dice.
/// `ejes`: la vuelta del programa (un canto escrito de costado se lee con la cara arriba, como lo
/// muestran la vista y el simulador; los tiempos y los largos no cambian).
pub fn totales(texto: &[u8], config: ConfiguracionSimulacion, radios: &[Q64], ejes: Option<cam_biblioteca::gcode::Ejes>) -> Result<Totales, TextoFijo<120>> {
    let mut t = Totales {
        movimientos: 0,
        tiempo: Q64::CERO,
        tiempo_corte: Q64::CERO,
        tiempo_rapidos: Q64::CERO,
        corte: Q64::CERO,
        rapidos: Q64::CERO,
        caja: Caja3::VACIA,
        caja_corte: Caja3::VACIA,
        secciones: [None; MAX_SECCIONES],
        n_secciones: 0,
        secciones_fuera: 0,
        herramientas: [None; MAX_HERRAMIENTAS],
        n_herramientas: 0,
        herramientas_fuera: 0,
        agujeros: 0,
        material: TextoFijo::vacio(),
        cara: TextoFijo::vacio(),
        origen: None,
    };
    // Las operaciones (con lugar de sobra para contar las que no entran).
    let mut empiezan = [(0u32, TextoFijo::<64>::vacio()); MAX_SECCIONES + 1];
    let mut n_empiezan = 0;
    let mut fuera = 0u32;
    comentarios(texto, &mut t, |linea, nombre| {
        if n_empiezan < empiezan.len() {
            empiezan[n_empiezan] = (linea, TextoFijo::de(nombre));
            n_empiezan += 1;
        } else {
            fuera += 1;
        }
    });
    agujeros(texto, |_| t.agujeros += 1);
    let mut sim = Simulador::nuevo(config).map_err(|_| TextoFijo::de("la configuración de la simulación no sirve"))?;
    let mut interprete = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(radios).con_ejes(ejes).con_torno(crate::torno::es_de_torno(texto));
    let (mut pedida, mut herramienta): (Option<u32>, Option<u32>) = (None, None);
    // La operación en curso: su lugar en `empiezan`.
    let mut actual: Option<usize> = None;
    let mut sig = 0usize;
    let contar = |t: &mut Totales, m: &cam_biblioteca::simulacion::MovimientoSimulado, herramienta: Option<u32>, actual: Option<usize>| {
        let d = m.duracion();
        let mv = &m.movimiento;
        t.movimientos += 1;
        t.tiempo += d;
        t.caja = t.caja.unir(mv.tramo.caja());
        let rapido = mv.tipo == TipoMovimiento::Rapido;
        if rapido {
            t.tiempo_rapidos += d;
            t.rapidos += mv.longitud;
        } else {
            t.tiempo_corte += d;
            t.corte += mv.longitud;
            t.caja_corte = t.caja_corte.unir(mv.tramo.caja());
        }
        if let Some(n) = herramienta {
            match t.herramientas[..t.n_herramientas].iter_mut().flatten().find(|u| u.t == n) {
                Some(u) => {
                    u.tiempo += d;
                    if !rapido {
                        u.corte += mv.longitud;
                    }
                }
                None if t.n_herramientas < MAX_HERRAMIENTAS => {
                    t.herramientas[t.n_herramientas] = Some(UsoHerramienta { t: n, linea: mv.linea, tiempo: d, corte: if rapido { Q64::CERO } else { mv.longitud } });
                    t.n_herramientas += 1;
                }
                None => {}
            }
        }
        if let Some(k) = actual {
            if let Some(s) = t.secciones[..t.n_secciones].iter_mut().flatten().find(|s| s.linea == empiezan[k].0) {
                s.movimientos += 1;
                s.tiempo += d;
            } else if t.n_secciones < MAX_SECCIONES {
                t.secciones[t.n_secciones] = Some(Seccion { nombre: empiezan[k].1, linea: empiezan[k].0, t: herramienta, movimientos: 1, tiempo: d });
                t.n_secciones += 1;
            } else {
                t.secciones_fuera += 1;
            }
        }
    };
    let mut cambios: [u32; MAX_HERRAMIENTAS + 1] = [0; MAX_HERRAMIENTAS + 1];
    let mut n_cambios = 0;
    let mut error: Option<TextoFijo<120>> = None;
    for l in Lineas::nuevo(texto) {
        let l = match l {
            Ok(l) => l,
            Err(e) => {
                let mut m = TextoFijo::vacio();
                let _ = write!(m, "{e}");
                error = Some(m);
                break;
            }
        };
        while sig < n_empiezan && empiezan[sig].0 <= l.numero_linea {
            actual = Some(sig);
            sig += 1;
        }
        if let Some(v) = l.valor(b'T') {
            pedida = u32::try_from(v.piso()).ok();
        }
        if l.codigos(b'M').any(|m| m == Q64::de_entero(6)) {
            herramienta = pedida;
            if let Some(n) = herramienta.filter(|n| !cambios[..n_cambios].contains(n)) {
                if n_cambios < cambios.len() {
                    cambios[n_cambios] = n;
                    n_cambios += 1;
                } else {
                    t.herramientas_fuera += 1;
                }
            }
        }
        let mut m = match interprete.procesar(&l) {
            Ok(m) => m,
            Err(e) => {
                let mut m = TextoFijo::vacio();
                let _ = write!(m, "{e}");
                error = Some(m);
                break;
            }
        };
        while let Some(mv) = m {
            m = interprete.siguiente();
            if let Ok(ms) = sim.agregar(&mv) {
                contar(&mut t, &ms, herramienta, actual);
            }
        }
    }
    if error.is_none() && interprete.fin().is_ok() {
        while let Some(mv) = interprete.siguiente() {
            if let Ok(ms) = sim.agregar(&mv) {
                contar(&mut t, &ms, herramienta, actual);
            }
        }
    }
    t.secciones_fuera += fuera;
    match error {
        Some(e) => Err(e),
        None => Ok(t),
    }
}

/// «3:05» (minutos y segundos) o «1:02:03» (con horas).
pub fn tiempo(segundos: Q64) -> TextoFijo<16> {
    let s = segundos.redondear().max(0) as u64;
    let mut t = TextoFijo::vacio();
    if s >= 3600 {
        let _ = write!(t, "{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    } else {
        let _ = write!(t, "{}:{:02}", s / 60, s % 60);
    }
    t
}

fn num(v: Q64) -> TextoFijo<24> {
    num_con(v, 3)
}

/// Con hasta `decimales` (sin ceros de más).
fn num_con(v: Q64, decimales: u32) -> TextoFijo<24> {
    let mut b = [0u8; 48];
    TextoFijo::de(v.escribir_corto(decimales, &mut b))
}

/// Escribe la hoja de setup en `hoja`. `programa`: su nombre (o vacío); `verificacion`: lo que
/// dio la simulación con el material, si se corrió.
pub fn escribir_hoja(hoja: &mut Hoja, programa: &str, texto: &[u8], config: ConfiguracionSimulacion, radios: &[Q64], ejes: Option<cam_biblioteca::gcode::Ejes>, biblioteca: &Biblioteca, verificacion: Option<&Verificacion>) {
    hoja.vaciar();
    let mut r: TextoFijo<200>;
    macro_rules! renglon {
        ($($a:tt)*) => {{
            r = TextoFijo::vacio();
            let _ = write!(r, $($a)*);
            hoja.renglon(r.como_str());
        }};
    }
    if programa.is_empty() {
        hoja.renglon("HOJA DE SETUP");
    } else {
        renglon!("HOJA DE SETUP · {programa}");
    }
    hoja.renglon("");
    let t = match totales(texto, config, radios, ejes) {
        Ok(t) => t,
        Err(e) => {
            renglon!("El programa tiene un error: {}", e.como_str());
            return;
        }
    };
    if !t.material.esta_vacio() {
        renglon!("Material: {}", t.material.como_str());
    }
    if !t.cara.esta_vacio() {
        renglon!("Cara: {}", t.cara.como_str());
    }
    if let Some(o) = t.origen {
        renglon!("Origen de trabajo: G{}", 53 + o as u32);
    }
    let caja = |nombre: &str, c: &Caja3, hoja: &mut Hoja| {
        if c.es_vacia() {
            return;
        }
        let mut r: TextoFijo<200> = TextoFijo::vacio();
        let _ = write!(
            r,
            "{nombre} X {} a {}   Y {} a {}   Z {} a {}",
            num(c.min.x).como_str(),
            num(c.max.x).como_str(),
            num(c.min.y).como_str(),
            num(c.max.y).como_str(),
            num(c.min.z).como_str(),
            num(c.max.z).como_str()
        );
        hoja.renglon(r.como_str());
    };
    caja("Recorrido:", &t.caja, hoja);
    caja("Corte:    ", &t.caja_corte, hoja);
    renglon!(
        "Tiempo: {} min (corte {}, rápidos {})   {} movimientos   {} mm cortando, {} mm en rápido",
        tiempo(t.tiempo).como_str(),
        tiempo(t.tiempo_corte).como_str(),
        tiempo(t.tiempo_rapidos).como_str(),
        t.movimientos,
        num_con(t.corte, 0).como_str(),
        num_con(t.rapidos, 0).como_str()
    );

    hoja.renglon("");
    renglon!("HERRAMIENTAS ({})", t.n_herramientas as u32 + t.herramientas_fuera);
    for u in t.herramientas[..t.n_herramientas].iter().flatten() {
        r = TextoFijo::vacio();
        let _ = write!(r, "T{:<3} ", u.t);
        match biblioteca.buscar(u.t) {
            Some(f) => {
                let _ = write!(r, "{}  Ø{}", f.herramienta.nombre.como_str(), num(f.herramienta.diametro).como_str());
                if let Some(p) = f.porta {
                    let _ = write!(r, "  voladizo {}  porta Ø{} × {}", num(p.voladizo).como_str(), num(p.diametro).como_str(), num(p.largo).como_str());
                }
            }
            None => r.agregar("(no está en la biblioteca)"),
        }
        let _ = write!(r, "   {} min   desde el renglón {}", tiempo(u.tiempo).como_str(), u.linea);
        hoja.renglon(r.como_str());
    }
    if t.herramientas_fuera > 0 {
        renglon!("… y {} más.", t.herramientas_fuera);
    }
    if t.n_herramientas == 0 && t.herramientas_fuera == 0 {
        hoja.renglon("Ninguna: el programa no cambia de herramienta (M6).");
    }

    hoja.renglon("");
    renglon!("OPERACIONES ({})", t.n_secciones as u32 + t.secciones_fuera);
    for (i, s) in t.secciones[..t.n_secciones].iter().flatten().enumerate() {
        r = TextoFijo::vacio();
        let _ = write!(r, "{:>2}  {}", i + 1, s.nombre.como_str());
        if let Some(n) = s.t {
            let _ = write!(r, "   T{n}");
        }
        let _ = write!(r, "   {} min   renglón {}", tiempo(s.tiempo).como_str(), s.linea);
        hoja.renglon(r.como_str());
    }
    if t.secciones_fuera > 0 {
        renglon!("… y {} más (su tiempo está en el total).", t.secciones_fuera);
    }
    if t.n_secciones == 0 && t.secciones_fuera == 0 {
        hoja.renglon("Sin comentarios de operación: va todo junto en el total.");
    }

    hoja.renglon("");
    renglon!("AGUJEROS ({})", t.agujeros);
    agujeros(texto, |a| {
        let mut r: TextoFijo<200> = TextoFijo::vacio();
        match a.t {
            Some(n) => {
                let _ = write!(r, "T{n:<3} ");
            }
            None => r.agregar("     "),
        }
        let _ = write!(r, "X{}  Y{}  fondo Z{}  G{}   renglón {}", num(a.x).como_str(), num(a.y).como_str(), num(a.z).como_str(), a.ciclo, a.linea);
        hoja.renglon(r.como_str());
    });
    if t.agujeros == 0 {
        hoja.renglon("Ninguno con ciclo fijo.");
    }

    hoja.renglon("");
    hoja.renglon("VERIFICACIÓN CON EL MATERIAL");
    match verificacion {
        None => hoja.renglon("No se corrió (Simulación → Verificar)."),
        Some(v) => {
            if v.rapidos + v.mordidas + v.porta + v.sujecion == 0 {
                hoja.renglon("Choques: ninguno.");
            } else {
                r = TextoFijo::vacio();
                r.agregar("Choques:");
                let mut coma = "";
                for (n, que) in [(v.rapidos, "en rápido por el material"), (v.mordidas, "cortando adentro de la pieza"), (v.porta, "del portaherramientas"), (v.sujecion, "contra la sujeción")] {
                    if n > 0 {
                        let _ = write!(r, "{coma} {n} {que}");
                        coma = ",";
                    }
                }
                if let Some(l) = v.primera_linea {
                    let _ = write!(r, " (el primero en el renglón {l})");
                }
                r.agregar(".");
                hoja.renglon(r.como_str());
            }
            match v.sobrante {
                None => hoja.renglon("Sin cortar: no hay pieza para comparar (el programa no salió del diseño)."),
                Some(s) if s.area == Q64::CERO => hoja.renglon("Sin cortar: nada, la pieza quedó como el diseño."),
                Some(s) => renglon!("Sin cortar: {} mm² quedaron hasta {} mm por encima de la pieza (en azul en la vista).", num_con(s.area, 1).como_str(), num(s.alto).como_str()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use cam_biblioteca::biblioteca::Porta;
    use std::string::String;
    use std::vec;

    const PROGRAMA: &str = "%
(generado por RustGraph CAM)
G21 G90 G17 G55
G0 Z5
(MATERIAL MDF 110 x 70 x 18)
(Perforado · AGUJEROS)
(T4 Broca 5)
T4 M6
M3 S3000
G0 X20 Y30
G98 G81 Z-20 R1 F300
X80 Y30
G80
G0 Z5
M5
(Contorno exterior · CORTE)
(T1 Fresa plana 6)
T1 M6
M3 S12000
G0 X-3 Y-3
G1 Z-18 F200
G1 X113 F800
G1 Y73
G1 X-3
G1 Y-3
G0 Z5
M5
M30
%
";

    fn hoja_de(texto: &str, b: &Biblioteca, v: Option<&Verificacion>) -> String {
        let mut bytes = vec![0u8; HOJA_BYTES];
        let mut inicios = vec![0u32; HOJA_RENGLONES];
        let mut h = Hoja::nueva(&mut bytes, &mut inicios);
        escribir_hoja(&mut h, "pieza.nc", texto.as_bytes(), ConfiguracionSimulacion::default(), &[], None, b, v);
        assert!(!h.cortada());
        // Los renglones y el texto dicen lo mismo.
        let mut junto = String::new();
        for k in 0..h.len() {
            junto.push_str(h.en(k));
            junto.push('\n');
        }
        assert_eq!(junto.as_bytes(), h.texto());
        junto
    }

    #[test]
    fn totales_operaciones_y_herramientas() {
        let t = totales(PROGRAMA.as_bytes(), ConfiguracionSimulacion::default(), &[], None).unwrap();
        assert_eq!(t.material.como_str(), "MDF 110 x 70 x 18");
        assert_eq!(t.origen, Some(2), "G55");
        assert_eq!(t.agujeros, 2);
        // Dos operaciones (los comentarios de las herramientas y del encabezado no cuentan).
        assert_eq!(t.n_secciones, 2);
        let s0 = t.secciones[0].unwrap();
        let s1 = t.secciones[1].unwrap();
        assert_eq!((s0.nombre.como_str(), s0.linea, s0.t), ("Perforado · AGUJEROS", 6, Some(4)));
        assert_eq!((s1.nombre.como_str(), s1.linea, s1.t), ("Contorno exterior · CORTE", 16, Some(1)));
        // Las herramientas, con lo que cortaron: el contorno 116 + 76 + 116 + 76 + la bajada 18.
        assert_eq!(t.n_herramientas, 2);
        let t1 = t.herramientas.iter().flatten().find(|u| u.t == 1).unwrap();
        assert_eq!(t1.corte, Q64::de_entero(116 + 76 + 116 + 76 + 23));
        // Lo de cada operación suma el total (lo que va antes de la primera queda afuera: el G0 Z5).
        let suma = s0.tiempo + s1.tiempo;
        assert!(suma <= t.tiempo && t.tiempo - suma < Q64::UNO, "{suma:?} {:?}", t.tiempo);
        assert_eq!(t.tiempo, t.tiempo_corte + t.tiempo_rapidos);
        // Mínimo y máximo de lo que corta.
        assert_eq!((t.caja_corte.min.x, t.caja_corte.max.x, t.caja_corte.min.z), (Q64::de_entero(-3), Q64::de_entero(113), Q64::de_entero(-20)));
        // El tiempo del contorno: 23 mm a 200 y 384 mm a 800 (más sus rápidos).
        let corte_contorno = Q64::de_fraccion(23 * 60, 200) + Q64::de_fraccion(384 * 60, 800);
        assert!(s1.tiempo >= corte_contorno, "{:?}", s1.tiempo);
    }

    #[test]
    fn los_agujeros_de_los_ciclos() {
        let mut v = vec![];
        agujeros(PROGRAMA.as_bytes(), |a| v.push(a));
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].x, v[0].y, v[0].z, v[0].ciclo, v[0].t, v[0].linea), (Q64::de_entero(20), Q64::de_entero(30), Q64::de_entero(-20), 81, Some(4), 11));
        assert_eq!((v[1].x, v[1].linea), (Q64::de_entero(80), 12));
        // Incremental, G83, y un G1 que corta el ciclo.
        let p = "T2 M6\nG0 X10 Y10\nG91 G83 Z-5 R1 Q2 F100\nX5\nY5\nG1 X1\nX9\n";
        let mut v = vec![];
        agujeros(p.as_bytes(), |a| v.push(a));
        let xy: vec::Vec<_> = v.iter().map(|a| (a.x, a.y, a.ciclo)).collect();
        let q = Q64::de_entero;
        assert_eq!(xy, [(q(10), q(10), 83), (q(15), q(10), 83), (q(15), q(15), 83)]);
    }

    #[test]
    fn la_hoja_de_setup() {
        let mut b = Biblioteca::de_fabrica();
        let mut f = *b.buscar(1).unwrap();
        f.porta = Some(Porta { diametro: Q64::de_entero(25), largo: Q64::de_entero(40), voladizo: Q64::de_entero(30) });
        b.reemplazar(1, f).unwrap();
        let h = hoja_de(PROGRAMA, &b, None);
        for esta in [
            "HOJA DE SETUP · pieza.nc\n",
            "Material: MDF 110 x 70 x 18\n",
            "Origen de trabajo: G55\n",
            "Corte:     X -3 a 113   Y -3 a 73   Z -20 a 5\n",
            "HERRAMIENTAS (2)\nT4   Broca 5  Ø5   ",
            "T1   Fresa plana 6  Ø6  voladizo 30  porta Ø25 × 40   ",
            "OPERACIONES (2)\n 1  Perforado · AGUJEROS   T4   ",
            " 2  Contorno exterior · CORTE   T1   ",
            "AGUJEROS (2)\nT4   X20  Y30  fondo Z-20  G81   renglón 11\nT4   X80  Y30  fondo Z-20  G81   renglón 12\n",
            "No se corrió (Simulación → Verificar).",
        ] {
            assert!(h.contains(esta), "falta «{esta}»:\n{h}");
        }
        // Con la verificación.
        let v = Verificacion { rapidos: 1, porta: 2, primera_linea: Some(21), sobrante: Some(Sobrante { area: Q64::de_fraccion(25, 2), alto: Q64::de_fraccion(5, 2) }), ..Verificacion::default() };
        let h = hoja_de(PROGRAMA, &b, Some(&v));
        assert!(h.contains("Choques: 1 en rápido por el material, 2 del portaherramientas (el primero en el renglón 21)."), "{h}");
        assert!(h.contains("Sin cortar: 12.5 mm² quedaron hasta 2.5 mm por encima de la pieza"), "{h}");
        let v = Verificacion { sobrante: Some(Sobrante::default()), ..Verificacion::default() };
        assert!(hoja_de(PROGRAMA, &b, Some(&v)).contains("Choques: ninguno.\nSin cortar: nada"));
        // Un programa sin comentarios ni cambios lo dice; uno con error, también.
        let h = hoja_de("G0 X10\nG1 X20 F100\n", &b, None);
        assert!(h.contains("Ninguna: el programa no cambia") && h.contains("Sin comentarios de operación") && h.contains("Ninguno con ciclo fijo."), "{h}");
        let h = hoja_de("G0 X10\nG1 X20 F100\nG2 X0\n", &b, None);
        assert!(h.contains("El programa tiene un error"), "{h}");
    }

    #[test]
    fn la_hoja_que_no_entra_lo_dice() {
        let mut bytes = vec![0u8; 200];
        let mut inicios = vec![0u32; 64];
        let mut h = Hoja::nueva(&mut bytes, &mut inicios);
        for _ in 0..40 {
            h.renglon("un renglón bastante largo para llenar");
        }
        assert!(h.cortada());
        assert!(h.en(h.len() - 1).contains("no entra entera"), "el último lo dice");
        assert!(h.texto().len() <= 200);
        // Por renglones también.
        let (mut bytes, mut inicios) = (vec![0u8; 4096], vec![0u32; 5]);
        let mut h = Hoja::nueva(&mut bytes, &mut inicios);
        for k in 0..10 {
            h.renglon(if k % 2 == 0 { "a" } else { "b" });
        }
        assert!(h.cortada() && h.len() <= 5 && h.en(h.len() - 1).contains("no entra"));
        assert_eq!(tiempo(Q64::de_entero(185)).como_str(), "3:05");
        assert_eq!(tiempo(Q64::de_entero(3723)).como_str(), "1:02:03");
    }
}
