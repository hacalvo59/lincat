//! **El código W escrito** (borrador 1, 2026-12-05): el cubo en texto, para escribirlo a mano y
//! para que el cubo lo escriba. Leer el texto arma el croquis sobre el lienzo de la maya; escribir
//! saca el texto de un croquis. Una orden por línea; `#` empieza un comentario.
//!
//! ```text
//! CW 1
//! BLOQUE 400 180 18          # los lados de la pieza (mm)
//! MAYA 0 9                   # el desplegado (0 = la cruz) y la celda (2^9 mm); o MAYA 0x… (la palabra)
//! CARA arriba                # lo que sigue va en esta cara, en sus coordenadas (mm)
//! CAPA vaciado               # la operación de lo que sigue: contorno, vaciado, perforado o grabado
//! PROF 2                     # profundidad hacia adentro (mm) de lo que sigue
//! P a 35 20                  # un punto con nombre
//! R a b                      # recta de a a b
//! A c a b                    # arco antihorario de a a b, con centro en c
//! T t 20 "ROBLE"             # texto en el punto t (sobre la línea base), de 20 mm
//! C c 4                      # círculo de radio 4 con centro en c
//! AGUJERO c                  # un agujero en c, a la profundidad vigente (el ciclo de taladrado)
//! H a b / V a b              # relaciones: a y b a la misma altura / en la misma vertical
//! DH a b 360 / DV a b 140    # cotas: b a 360 a la derecha de a / 140 más arriba (con signo)
//! D a b 50                   # cota: a 50 de distancia
//! RADIO c 15 / IGUAL c d     # el arco (o círculo) de centro c mide 15 / los de centros c y d, iguales
//! FIJO a                     # anclado
//! HERRAMIENTA 5              # la del setup del taller, para las capas que siguen (0: sin asignar)
//! COMPENSA izquierda         # izquierda / derecha / no (G41 / G42 / G40)
//! GIRO 18000                 # el giro del husillo (S; 0: sin asignar)
//! AVANCE 1200                # el avance (F, mm/min; 0: sin asignar)
//! CAMBIO manual              # cómo se cambia la herramienta: automatico (T M6) o manual (M0)
//! PARALELO a b c d           # la recta a-b paralela a c-d (PERP: perpendicular)
//! TANG a b c                 # la recta a-b tangente al arco (o círculo) de centro c
//! SIMETRICO p q a b          # p y q simétricos respecto de la recta a-b
//! MEDIO p a b                # p en el medio de la recta a-b
//! ANGULO a b c d 30          # de la recta a-b a la c-d, 30° (con signo, antihorario)
//! ```
//!
//! **La intención:** un punto queda fijo salvo que una relación o una cota lo nombre (lo que es
//! solo geometría no se mueve); `FIJO` lo ancla igual. Con relaciones o cotas, la carga resuelve el
//! croquis (el resolutor y la pasada exacta) antes de acondicionarlo.
//!
//! Los números van en mm (los lee el motor, hasta 20 decimales); al escribir, el decimal más corto
//! que vuelve al mismo Q64 (leer lo escrito da los mismos bits). Sin asignación dinámica: los nombres, en una tabla fija.

use crate::restriccion::Tipo;
use crate::{Croquis, Forma, MAX_CAPAS, MAX_PUNTOS};
use motor::q64::{Punto2, Q64};
use tensor::maya::{cara, ByteCara, Maya};

/// La operación de una capa: qué se hace con su geometría. **No dice con qué herramienta, ni con
/// qué offset, ni de qué lado de la línea**: eso lo elige el operador en el CNC (LA-NORMA).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Operacion {
    #[default]
    Contorno,
    Vaciado,
    Perforado,
    Grabado,
}

impl Operacion {
    pub const NOMBRES: [&'static str; 4] = ["contorno", "vaciado", "perforado", "grabado"];
    pub const TODAS: [Operacion; 4] = [Operacion::Contorno, Operacion::Vaciado, Operacion::Perforado, Operacion::Grabado];
    pub fn nombre(self) -> &'static str {
        Self::NOMBRES[self as usize]
    }
}

/// La compensación de radio de una capa, si el taller la asigna (G41 / G42 / G40).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Compensa {
    #[default]
    No,
    Izquierda,
    Derecha,
}

impl Compensa {
    pub const NOMBRES: [&'static str; 3] = ["no", "izquierda", "derecha"];
    pub const TODAS: [Compensa; 3] = [Compensa::No, Compensa::Izquierda, Compensa::Derecha];
    pub fn nombre(self) -> &'static str {
        Self::NOMBRES[self as usize]
    }
}

/// Cómo se cambia la herramienta (para todo el programa).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Cambio {
    /// Con el cambiador de la máquina: T M6.
    #[default]
    Automatico,
    /// A mano: M0 con el aviso de qué herramienta poner.
    Manual,
}

/// **Lo que define una capa**: su operación, su profundidad y, si el taller la asigna, la
/// herramienta del setup con su compensación, su giro y su avance (0 o «no»: sin asignar; el
/// operador lo pone en el CNC).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Ajuste {
    pub operacion: Operacion,
    pub prof: Q64,
    pub herramienta: u16,
    pub compensa: Compensa,
    pub giro: u32,
    pub avance: Q64,
}

impl Ajuste {
    /// Contorno a 0, sin herramienta asignada.
    pub const INICIAL: Ajuste = Ajuste { operacion: Operacion::Contorno, prof: Q64::CERO, herramienta: 0, compensa: Compensa::No, giro: 0, avance: Q64::CERO };
}

/// Lo que el código W dice además del croquis: la maya, los lados, el ajuste de cada capa y
/// cómo se cambia la herramienta.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Programa {
    pub maya: Maya,
    pub lados: [Q64; 3],
    pub prof: [Q64; MAX_CAPAS],
    pub operacion: [Operacion; MAX_CAPAS],
    pub herramienta: [u16; MAX_CAPAS],
    pub compensa: [Compensa; MAX_CAPAS],
    pub giro: [u32; MAX_CAPAS],
    pub avance: [Q64; MAX_CAPAS],
    pub cambio: Cambio,
}

impl Programa {
    pub const VACIO: Programa = Programa {
        maya: Maya::estandar(9),
        lados: [Q64::CERO; 3],
        prof: [Q64::CERO; MAX_CAPAS],
        operacion: [Operacion::Contorno; MAX_CAPAS],
        herramienta: [0; MAX_CAPAS],
        compensa: [Compensa::No; MAX_CAPAS],
        giro: [0; MAX_CAPAS],
        avance: [Q64::CERO; MAX_CAPAS],
        cambio: Cambio::Automatico,
    };

    /// El ajuste de una capa.
    pub fn ajuste(&self, capa: u8) -> Ajuste {
        let i = capa as usize;
        Ajuste { operacion: self.operacion[i], prof: self.prof[i], herramienta: self.herramienta[i], compensa: self.compensa[i], giro: self.giro[i], avance: self.avance[i] }
    }

    fn poner(&mut self, capa: u8, a: Ajuste) {
        let i = capa as usize;
        (self.operacion[i], self.prof[i], self.herramienta[i], self.compensa[i], self.giro[i], self.avance[i]) = (a.operacion, a.prof, a.herramienta, a.compensa, a.giro, a.avance);
    }
}

/// La capa del croquis para un ajuste: la que ya lo tiene, o una nueva (se elige recién cuando
/// una entidad la necesita: las órdenes sueltas no dejan capas sin usar). `usadas` cuenta las
/// capas con ajuste; empieza en 1, porque la capa 0 del croquis es la del ajuste inicial.
pub fn capa_para(c: &mut Croquis, prog: &mut Programa, usadas: &mut usize, a: Ajuste) -> Result<u8, &'static str> {
    if let Some(i) = (0..*usadas).find(|&i| prog.ajuste(i as u8) == a) {
        return Ok(i as u8);
    }
    if *usadas >= MAX_CAPAS || c.n_capas >= MAX_CAPAS {
        return Err("demasiadas capas");
    }
    let mut nombre = [0u8; 24];
    let mut w = Escritor { b: &mut nombre, n: 0 };
    let _ = core::fmt::Write::write_str(&mut w, a.operacion.nombre());
    let _ = core::fmt::Write::write_char(&mut w, ' ');
    let _ = escribir_numero(-a.prof, &mut w);
    if a.herramienta != 0 {
        let _ = core::fmt::Write::write_fmt(&mut w, format_args!(" T{}", a.herramienta));
    }
    // El nombre no puede repetir el de otra capa con otro ajuste: se le suma su número.
    let repetido = c.buscar_capa(core::str::from_utf8(&w.b[..w.n]).unwrap_or("")).is_some();
    if repetido {
        let _ = core::fmt::Write::write_fmt(&mut w, format_args!(" #{}", c.n_capas));
    }
    let n = w.n;
    let i = c.agregar_capa(core::str::from_utf8(&nombre[..n]).unwrap_or("capa")).ok_or("capas")?;
    prog.poner(i, a);
    *usadas = (*usadas).max(i as usize + 1);
    Ok(i)
}

/// Un error de lectura: la línea y qué pasó.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ErrorW {
    pub linea: u32,
    pub que: &'static str,
}

const MAX_NOMBRES: usize = 512;
const LARGO: usize = 12;

/// Un número en mm → Q64: el lector del motor (redondeado al más cercano; lo que escribe
/// [`escribir_numero`] vuelve exacto).
pub fn numero(s: &str) -> Option<Q64> {
    if s.is_empty() || s.contains(',') {
        return None;
    }
    Q64::leer(s.as_bytes())
}

/// Un Q64 en mm: el decimal más corto que vuelve al mismo número al leerlo (0,1 sale "0.1").
pub fn escribir_numero<W: core::fmt::Write + ?Sized>(v: Q64, out: &mut W) -> core::fmt::Result {
    let mut b = [0u8; 48];
    out.write_str(v.escribir_justo(&mut b))
}

/// **Leer** el código W: arma el croquis `c` (lo limpia antes) y devuelve el programa.
pub fn leer(texto: &str, c: &mut Croquis) -> Result<Programa, ErrorW> {
    c.limpiar();
    let mut prog = Programa::VACIO;
    // El ajuste vigente (la capa se elige recién cuando una entidad la necesita).
    let mut aj = Ajuste::INICIAL;
    let mut nombres = [([0u8; LARGO], 0u8, 0u16); MAX_NOMBRES];
    let mut nn = 0usize;
    let mut origen = [0i128; 2];
    // La capa 0 del croquis (la de siempre) es la del ajuste inicial: cuenta desde el comienzo.
    let mut capas_usadas = 1usize;
    let mut cabecera = false;
    // Los puntos que nombra una relación o una cota (quedan libres) y los anclados con FIJO.
    let mut nombrado = [false; MAX_PUNTOS];
    let mut anclado = [false; MAX_PUNTOS];
    for (k, crudo) in texto.lines().enumerate() {
        let linea = k as u32 + 1;
        let err = |que| ErrorW { linea, que };
        let sin_comentario = match (crudo.find('#'), crudo.find('"')) {
            (Some(h), Some(q)) if q < h => crudo, // el # va dentro del texto entre comillas
            (Some(h), _) => &crudo[..h],
            _ => crudo,
        };
        let mut t = sin_comentario.split_whitespace();
        let Some(orden) = t.next() else { continue };
        let num = |x: Option<&str>| x.and_then(numero).ok_or(err("número"));
        let buscar = |nombres: &[([u8; LARGO], u8, u16)], n: usize, x: Option<&str>| {
            let x = x.ok_or(err("falta un nombre"))?.as_bytes();
            nombres[..n].iter().find(|e| &e.0[..e.1 as usize] == x).map(|e| e.2).ok_or(err("punto sin definir"))
        };
        match orden {
            "CW" => {
                if t.next() != Some("1") {
                    return Err(err("versión: CW 1"));
                }
                cabecera = true;
            }
            _ if !cabecera => return Err(err("falta la cabecera CW 1")),
            "BLOQUE" => prog.lados = [num(t.next())?, num(t.next())?, num(t.next())?],
            "MAYA" => {
                let a = t.next().ok_or(err("MAYA: desplegado y celda, o la palabra"))?;
                prog.maya = if let Some(h) = a.strip_prefix("0x") {
                    Maya(u64::from_str_radix(h, 16).map_err(|_| err("palabra de maya"))?)
                } else {
                    let d: u8 = a.parse().map_err(|_| err("desplegado"))?;
                    let celda: u8 = t.next().and_then(|x| x.parse().ok()).ok_or(err("celda"))?;
                    if d > 10 || celda > 15 {
                        return Err(err("desplegado 0–10, celda 0–15"));
                    }
                    Maya::nueva([0, 1, 2, 3, 4, 5].map(|i| ByteCara::nuevo(i, 0, false, false)), d, celda)
                };
            }
            "CARA" => {
                let n = t.next().ok_or(err("CARA: el nombre"))?;
                let i = cara::NOMBRES.iter().position(|&x| x == n).ok_or(err("cara: abajo, izquierda, frente, derecha, fondo o arriba"))?;
                origen = prog.maya.origen(i as u8).ok_or(err("la cara no está en el desplegado"))?;
            }
            "PROF" => aj.prof = -num(t.next())?,
            "CAPA" => {
                let n = t.next().ok_or(err("CAPA: contorno, vaciado, perforado o grabado"))?;
                aj.operacion = Operacion::TODAS[Operacion::NOMBRES.iter().position(|&x| x == n).ok_or(err("CAPA: contorno, vaciado, perforado o grabado"))?];
            }
            "HERRAMIENTA" => aj.herramienta = t.next().and_then(|x| x.parse().ok()).ok_or(err("HERRAMIENTA: el número del setup (0: sin asignar)"))?,
            "COMPENSA" => {
                let n = t.next().ok_or(err("COMPENSA: izquierda, derecha o no"))?;
                aj.compensa = Compensa::TODAS[Compensa::NOMBRES.iter().position(|&x| x == n).ok_or(err("COMPENSA: izquierda, derecha o no"))?];
            }
            "GIRO" => aj.giro = t.next().and_then(|x| x.parse().ok()).ok_or(err("GIRO: vueltas por minuto (0: sin asignar)"))?,
            "AVANCE" => aj.avance = num(t.next())?,
            "CAMBIO" => {
                prog.cambio = match t.next() {
                    Some("automatico") => Cambio::Automatico,
                    Some("manual") => Cambio::Manual,
                    _ => return Err(err("CAMBIO: automatico o manual")),
                };
            }
            "P" => {
                let n = t.next().ok_or(err("P: nombre x y"))?;
                if n.len() > LARGO || nn == MAX_NOMBRES {
                    return Err(err("nombre largo o demasiados puntos"));
                }
                let (x, y) = (num(t.next())?, num(t.next())?);
                let i = c.agregar_punto(Punto2::new(Q64(origen[0] + x.0), Q64(origen[1] + y.0))).ok_or(err("puntos"))?;
                c.puntos[i as usize].fijo = true;
                nombres[nn].0[..n.len()].copy_from_slice(n.as_bytes());
                nombres[nn].1 = n.len() as u8;
                nombres[nn].2 = i;
                nn += 1;
            }
            "R" => {
                let (a, b) = (buscar(&nombres, nn, t.next())?, buscar(&nombres, nn, t.next())?);
                let capa = capa_para(c, &mut prog, &mut capas_usadas, aj).map_err(err)?;
                c.agregar_linea(a, b, capa).ok_or(err("entidades"))?;
            }
            "A" => {
                let (ce, a, b) = (buscar(&nombres, nn, t.next())?, buscar(&nombres, nn, t.next())?, buscar(&nombres, nn, t.next())?);
                let capa = capa_para(c, &mut prog, &mut capas_usadas, aj).map_err(err)?;
                c.agregar_arco(ce, a, b, capa).ok_or(err("entidades"))?;
            }
            "C" => {
                let ce = buscar(&nombres, nn, t.next())?;
                let r = num(t.next())?;
                let capa = capa_para(c, &mut prog, &mut capas_usadas, aj).map_err(err)?;
                c.agregar_circulo(ce, r, capa).ok_or(err("entidades"))?;
            }
            "AGUJERO" => {
                let p = buscar(&nombres, nn, t.next())?;
                let capa = capa_para(c, &mut prog, &mut capas_usadas, aj).map_err(err)?;
                c.agregar_punto_suelto(p, capa).ok_or(err("entidades"))?;
            }
            "H" | "V" | "DH" | "DV" | "D" => {
                let (a, b) = (buscar(&nombres, nn, t.next())?, buscar(&nombres, nn, t.next())?);
                let tipo = match orden {
                    "H" => Tipo::Horizontal { a, b },
                    "V" => Tipo::Vertical { a, b },
                    _ => {
                        let v = num(t.next())?;
                        let signo = if v.0 < 0 { -1 } else { 1 };
                        match orden {
                            "DH" => Tipo::DistanciaH { a, b, v: v.abs(), signo },
                            "DV" => Tipo::DistanciaV { a, b, v: v.abs(), signo },
                            _ => Tipo::Distancia { a, b, v: v.abs() },
                        }
                    }
                };
                c.agregar_restriccion(tipo, Punto2::ORIGEN).ok_or(err("restricciones"))?;
                nombrado[a as usize] = true;
                nombrado[b as usize] = true;
            }
            "RADIO" | "IGUAL" => {
                // El arco o círculo de centro dado.
                let entidad = |c: &Croquis, ce: u16| {
                    (0..c.n_entidades as u16).find(|&e| matches!(c.forma(e), Forma::Arco { c: x, .. } | Forma::Circulo { c: x, .. } if x == ce)).ok_or(err("no hay arco con ese centro"))
                };
                let ce = buscar(&nombres, nn, t.next())?;
                let e1 = entidad(c, ce)?;
                let tipo = if orden == "RADIO" {
                    Tipo::Radio { e: e1, v: num(t.next())? }
                } else {
                    let ce2 = buscar(&nombres, nn, t.next())?;
                    Tipo::Igual { e1, e2: entidad(c, ce2)? }
                };
                c.agregar_restriccion(tipo, Punto2::ORIGEN).ok_or(err("restricciones"))?;
                for e in [e1] {
                    if let Forma::Arco { c: x, a, b } = c.forma(e) {
                        for p in [x, a, b] {
                            nombrado[p as usize] = true;
                        }
                    }
                }
            }
            "PARALELO" | "PERP" | "TANG" | "SIMETRICO" | "MEDIO" | "ANGULO" => {
                let recta = |c: &Croquis, a: u16, b: u16| {
                    (0..c.n_entidades as u16).find(|&e| matches!(c.forma(e), Forma::Linea { a: x, b: y } if (x, y) == (a, b) || (x, y) == (b, a))).ok_or(err("no hay recta entre esos puntos"))
                };
                let arco = |c: &Croquis, ce: u16| {
                    (0..c.n_entidades as u16).find(|&e| matches!(c.forma(e), Forma::Arco { c: x, .. } | Forma::Circulo { c: x, .. } if x == ce)).ok_or(err("no hay arco con ese centro"))
                };
                let mut pts = [0u16; 4];
                let cuantos = match orden {
                    "TANG" | "MEDIO" => 3,
                    _ => 4,
                };
                for p in pts.iter_mut().take(cuantos) {
                    *p = buscar(&nombres, nn, t.next())?;
                }
                let tipo = match orden {
                    "PARALELO" => Tipo::Paralelo { e1: recta(c, pts[0], pts[1])?, e2: recta(c, pts[2], pts[3])? },
                    "PERP" => Tipo::Perpendicular { e1: recta(c, pts[0], pts[1])?, e2: recta(c, pts[2], pts[3])? },
                    "TANG" => {
                        // El lado: dónde queda el centro respecto de la recta, como está dibujado.
                        let (a, b, ce) = (c.p(pts[0]), c.p(pts[1]), c.p(pts[2]));
                        let cruz = (b - a).cruz_ancho(&(ce - a));
                        Tipo::Tangente { e1: recta(c, pts[0], pts[1])?, e2: arco(c, pts[2])?, signo: if cruz.es_negativo() { -1 } else { 1 } }
                    }
                    "SIMETRICO" => Tipo::Simetrico { p: pts[0], q: pts[1], e: recta(c, pts[2], pts[3])? },
                    "MEDIO" => Tipo::PuntoMedio { p: pts[0], e: recta(c, pts[1], pts[2])? },
                    _ => {
                        let grados = num(t.next())?;
                        Tipo::Angulo { e1: recta(c, pts[0], pts[1])?, e2: recta(c, pts[2], pts[3])?, v: grados.mul_div(Q64::PI, Q64::de_entero(180)) }
                    }
                };
                c.agregar_restriccion(tipo, Punto2::ORIGEN).ok_or(err("restricciones"))?;
                for &p in &pts[..cuantos] {
                    nombrado[p as usize] = true;
                }
                if let Tipo::Tangente { e2, .. } = tipo {
                    if let Forma::Arco { a, b, .. } = c.forma(e2) {
                        nombrado[a as usize] = true;
                        nombrado[b as usize] = true;
                    }
                }
            }
            "FIJO" => {
                let p = buscar(&nombres, nn, t.next())?;
                anclado[p as usize] = true;
            }
            "T" => {
                let p = buscar(&nombres, nn, t.next())?;
                let alto = num(t.next())?;
                let (i, f) = (sin_comentario.find('"').ok_or(err("el texto va entre comillas"))?, sin_comentario.rfind('"').unwrap());
                if f <= i {
                    return Err(err("el texto va entre comillas"));
                }
                let capa = capa_para(c, &mut prog, &mut capas_usadas, aj).map_err(err)?;
                c.agregar_texto(p, &sin_comentario[i + 1..f], alto, capa).ok_or(err("textos"))?;
            }
            _ => return Err(err("orden desconocida")),
        }
    }
    if !cabecera {
        return Err(ErrorW { linea: 0, que: "vacío: falta CW 1" });
    }
    // Lo nombrado por una relación o cota queda libre, salvo que esté anclado.
    for i in 0..c.n_puntos {
        c.puntos[i].fijo = !nombrado[i] || anclado[i];
    }
    Ok(prog)
}

/// Escribe en un búfer fijo (sin asignación).
struct Escritor<'a> {
    b: &'a mut [u8],
    n: usize,
}

impl core::fmt::Write for Escritor<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let s = s.as_bytes();
        if self.n + s.len() > self.b.len() {
            return Err(core::fmt::Error);
        }
        self.b[self.n..self.n + s.len()].copy_from_slice(s);
        self.n += s.len();
        Ok(())
    }
}

/// **Escribir** el código W de un croquis puesto en la maya: primero los puntos, en su orden (el
/// número de cada punto es dato: al volver a leer queda el mismo), con el nombre `p` + su número y
/// en coordenadas de su cara; después las entidades, agrupadas por profundidad.
pub fn escribir(c: &Croquis, prog: &Programa, out: &mut impl core::fmt::Write) -> core::fmt::Result {
    writeln!(out, "CW 1")?;
    out.write_str("BLOQUE")?;
    for l in prog.lados {
        out.write_char(' ')?;
        escribir_numero(l, out)?;
    }
    writeln!(out, "\nMAYA {:#018x}", prog.maya.0)?;
    if prog.cambio == Cambio::Manual {
        writeln!(out, "CAMBIO manual")?;
    }
    let m = prog.maya;
    let k = 64 + m.celda_bits();
    let casilla_de = |p: Punto2| m.casilla((p.x.0 >> k) as i64, (p.y.0 >> k) as i64);
    let mut cara_actual = u8::MAX;
    for i in 0..c.n_puntos {
        let q = c.puntos[i].p;
        let casilla = casilla_de(q);
        if casilla != cara_actual {
            cara_actual = casilla;
            writeln!(out, "CARA {}", cara::NOMBRES[(casilla % 6) as usize])?;
        }
        let o = m.origen(casilla).unwrap_or([0, 0]);
        write!(out, "P p{i} ")?;
        escribir_numero(Q64(q.x.0 - o[0]), out)?;
        out.write_char(' ')?;
        escribir_numero(Q64(q.y.0 - o[1]), out)?;
        out.write_char('\n')?;
    }
    let mut capa_actual = u8::MAX;
    // Las entidades agrupadas por capa, en el orden de las capas: ese es el orden del proceso, y
    // al volver a leer las capas se crean en el mismo orden.
    let en_orden = (0..MAX_CAPAS as u8).flat_map(|k| (0..c.n_entidades as u16).filter(move |&e| c.entidades[e as usize].capa == k));
    for e in en_orden {
        let ent = &c.entidades[e as usize];
        if !matches!(ent.forma, Forma::Linea { .. } | Forma::Arco { .. } | Forma::Texto { .. } | Forma::Circulo { .. } | Forma::Punto { .. }) {
            continue;
        }
        if ent.capa != capa_actual {
            let (antes, a) = (if capa_actual == u8::MAX { Ajuste::INICIAL } else { prog.ajuste(capa_actual) }, prog.ajuste(ent.capa));
            if capa_actual == u8::MAX || antes.operacion != a.operacion {
                writeln!(out, "CAPA {}", a.operacion.nombre())?;
            }
            if antes.herramienta != a.herramienta {
                writeln!(out, "HERRAMIENTA {}", a.herramienta)?;
            }
            if antes.compensa != a.compensa {
                writeln!(out, "COMPENSA {}", a.compensa.nombre())?;
            }
            if antes.giro != a.giro {
                writeln!(out, "GIRO {}", a.giro)?;
            }
            if antes.avance != a.avance {
                out.write_str("AVANCE ")?;
                escribir_numero(a.avance, out)?;
                out.write_char('\n')?;
            }
            capa_actual = ent.capa;
            out.write_str("PROF ")?;
            escribir_numero(-a.prof, out)?;
            out.write_char('\n')?;
        }
        match ent.forma {
            Forma::Linea { a, b } => writeln!(out, "R p{a} p{b}")?,
            Forma::Arco { c: ce, a, b } => writeln!(out, "A p{ce} p{a} p{b}")?,
            Forma::Circulo { c: ce, r } => {
                write!(out, "C p{ce} ")?;
                escribir_numero(r, out)?;
                out.write_char('\n')?;
            }
            Forma::Punto { p } => writeln!(out, "AGUJERO p{p}")?,
            Forma::Texto { p, .. } => {
                let t = c.texto(e).unwrap();
                write!(out, "T p{p} ")?;
                escribir_numero(t.altura, out)?;
                writeln!(out, " \"{}\"", t.como_str())?;
            }
            _ => {}
        }
    }
    // Las relaciones y cotas; y FIJO para los anclados que nombran.
    fn cota<W: core::fmt::Write>(out: &mut W, orden: &str, a: u16, b: u16, v: Option<Q64>, nombrado: &mut [bool]) -> core::fmt::Result {
        write!(out, "{orden} p{a} p{b}")?;
        if let Some(v) = v {
            out.write_char(' ')?;
            escribir_numero(v, out)?;
        }
        nombrado[a as usize] = true;
        nombrado[b as usize] = true;
        out.write_char('\n')
    }
    let mut nombrado = [false; MAX_PUNTOS];
    let centro = |e: u16| match c.forma(e) {
        Forma::Arco { c: x, .. } | Forma::Circulo { c: x, .. } => x,
        _ => 0,
    };
    let del_arco = |e: u16, nombrado: &mut [bool]| {
        if let Forma::Arco { c: x, a, b } = c.forma(e) {
            for p in [x, a, b] {
                nombrado[p as usize] = true;
            }
        }
    };
    for r in c.vivas_restricciones() {
        match c.restricciones[r as usize].tipo {
            Tipo::Horizontal { a, b } => cota(out, "H", a, b, None, &mut nombrado)?,
            Tipo::Vertical { a, b } => cota(out, "V", a, b, None, &mut nombrado)?,
            Tipo::DistanciaH { a, b, v, signo } => cota(out, "DH", a, b, Some(if signo < 0 { -v } else { v }), &mut nombrado)?,
            Tipo::DistanciaV { a, b, v, signo } => cota(out, "DV", a, b, Some(if signo < 0 { -v } else { v }), &mut nombrado)?,
            Tipo::Distancia { a, b, v } => cota(out, "D", a, b, Some(v), &mut nombrado)?,
            Tipo::Radio { e, v } => {
                write!(out, "RADIO p{} ", centro(e))?;
                escribir_numero(v, out)?;
                out.write_char('\n')?;
                del_arco(e, &mut nombrado);
            }
            Tipo::Igual { e1, e2 } => {
                writeln!(out, "IGUAL p{} p{}", centro(e1), centro(e2))?;
                del_arco(e1, &mut nombrado);
            }
            Tipo::Paralelo { e1, e2 } | Tipo::Perpendicular { e1, e2 } | Tipo::Angulo { e1, e2, .. } => {
                let (Forma::Linea { a, b }, Forma::Linea { a: c2, b: d2 }) = (c.forma(e1), c.forma(e2)) else { continue };
                let orden = match c.restricciones[r as usize].tipo {
                    Tipo::Paralelo { .. } => "PARALELO",
                    Tipo::Perpendicular { .. } => "PERP",
                    _ => "ANGULO",
                };
                write!(out, "{orden} p{a} p{b} p{c2} p{d2}")?;
                if let Tipo::Angulo { v, .. } = c.restricciones[r as usize].tipo {
                    out.write_char(' ')?;
                    escribir_numero(v.mul_div(Q64::de_entero(180), Q64::PI), out)?;
                }
                out.write_char('\n')?;
                for x in [a, b, c2, d2] {
                    nombrado[x as usize] = true;
                }
            }
            Tipo::Tangente { e1, e2, .. } => {
                let (Forma::Linea { a, b }, Some(ce)) = (c.forma(e1), Some(centro(e2))) else { continue };
                writeln!(out, "TANG p{a} p{b} p{ce}")?;
                for x in [a, b, ce] {
                    nombrado[x as usize] = true;
                }
                del_arco(e2, &mut nombrado);
            }
            Tipo::Simetrico { p, q, e } => {
                let Forma::Linea { a, b } = c.forma(e) else { continue };
                writeln!(out, "SIMETRICO p{p} p{q} p{a} p{b}")?;
                for x in [p, q, a, b] {
                    nombrado[x as usize] = true;
                }
            }
            Tipo::PuntoMedio { p, e } => {
                let Forma::Linea { a, b } = c.forma(e) else { continue };
                writeln!(out, "MEDIO p{p} p{a} p{b}")?;
                for x in [p, a, b] {
                    nombrado[x as usize] = true;
                }
            }
            _ => {}
        }
    }
    for i in 0..c.n_puntos {
        if nombrado[i] && c.puntos[i].fijo {
            writeln!(out, "FIJO p{i}")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::pruebas::croquis;
    use std::string::String;

    #[test]
    fn los_numeros_van_y_vuelven_exactos() {
        // Crudos Q64 cualesquiera (fracciones que no son decimales cortos): vuelven bit a bit.
        for v in [0i128, 1, -1, 1 << 64, -(7 << 64) - 12345, (1 << 64) - 1, 123_456_789_012_345_678_901, (1 << 90) + 77] {
            let mut s = String::new();
            escribir_numero(Q64(v), &mut s).unwrap();
            assert_eq!(numero(&s), Some(Q64(v)), "{v} → {s}");
        }
        assert_eq!(numero("12.5"), Some(Q64(25 << 63)));
        assert_eq!(numero("-0.25"), Some(Q64(-(1 << 62))));
        assert_eq!(numero("1.2.3"), None);
    }

    const TAPA: &str = "CW 1
# una tapa: 400 x 180 x 18
BLOQUE 400 180 18
MAYA 0 9
CARA arriba
PROF 2
P c 50 50
P a 50 30
P b 70 50
A c a b
R b a
PROF 1
P t 100 90
T t 20 \"ROBLE # 1\"
CAPA perforado
PROF 18
P o 200 120
C o 6.5
AGUJERO o
CAPA contorno
CARA frente
PROF 3.5
P g 0 9
P h 400 9
R g h
";

    #[test]
    fn leer_un_programa_a_mano() {
        let c = croquis();
        let prog = leer(TAPA, c).unwrap();
        assert_eq!(prog.lados, [Q64::de_entero(400), Q64::de_entero(180), Q64::de_entero(18)]);
        assert_eq!((c.n_puntos, c.n_entidades), (7, 6));
        assert_eq!(c.forma(3), Forma::Circulo { c: 4, r: Q64::de_fraccion(13, 2) });
        assert_eq!(c.forma(4), Forma::Punto { p: 4 });
        assert_eq!(c.texto(2).unwrap().como_str(), "ROBLE # 1", "el # dentro de las comillas no es comentario");
        // El punto a de la cara de arriba: la celda de arriba (columna 1, fila 2) + (50, 30).
        let o = prog.maya.origen(cara::ARRIBA).unwrap();
        assert_eq!(c.p(1), Punto2::new(Q64(o[0] + (50 << 64)), Q64(o[1] + (30 << 64))));
        assert_eq!(prog.prof[c.entidades[0].capa as usize], Q64::de_entero(-2));
        assert_eq!(prog.prof[c.entidades[2].capa as usize], Q64::de_entero(-1));
        assert_eq!(prog.prof[c.entidades[4].capa as usize], Q64::de_entero(-18));
        assert_eq!(prog.operacion[c.entidades[4].capa as usize], Operacion::Perforado);
        assert_eq!(prog.operacion[c.entidades[5].capa as usize], Operacion::Contorno);
        assert_eq!(prog.prof[c.entidades[5].capa as usize], -Q64::de_fraccion(7, 2));
    }

    #[test]
    fn escribir_y_volver_a_leer_da_lo_mismo() {
        let c = croquis();
        let prog = leer(TAPA, c).unwrap();
        let mut s = String::new();
        escribir(c, &prog, &mut s).unwrap();
        let d = croquis();
        let prog2 = leer(&s, d).unwrap();
        assert_eq!(prog2.maya, prog.maya);
        assert_eq!(prog2.lados, prog.lados);
        assert_eq!(c.n_puntos, d.n_puntos);
        for i in 0..c.n_puntos {
            assert_eq!(c.puntos[i].p, d.puntos[i].p, "punto {i}\n{s}");
        }
        for e in 0..c.n_entidades {
            assert_eq!(c.entidades[e].forma, d.entidades[e].forma);
            assert_eq!(prog.prof[c.entidades[e].capa as usize], prog2.prof[d.entidades[e].capa as usize]);
            assert_eq!(prog.operacion[c.entidades[e].capa as usize], prog2.operacion[d.entidades[e].capa as usize], "{s}");
        }
    }

    const CON_COTAS: &str = "CW 1
BLOQUE 200 100 20
MAYA 0 9
CARA arriba
PROF 2
P a 10 10
P b 150 12
P d 150 80
R a b
R b d
H a b
V b d
DH a b 140
DV b d 70
FIJO a
P t 20 50
T t 10 \"X\"
";

    #[test]
    fn la_intencion_se_escribe_y_se_resuelve() {
        let c = croquis();
        let prog = leer(CON_COTAS, c).unwrap();
        // a, anclado; b y d, libres (los nombran las cotas); t, fijo (solo geometría).
        assert_eq!((c.puntos[0].fijo, c.puntos[1].fijo, c.puntos[2].fijo, c.puntos[3].fijo), (true, false, false, true));
        let s = crate::pruebas::nuevo::<crate::Resolutor>();
        assert_eq!(s.resolver(c), crate::Resultado::Resuelto);
        assert_eq!(c.exacto(), (4, 0, 4));
        let o = prog.maya.origen(cara::ARRIBA).unwrap();
        assert_eq!(c.p(1), Punto2::new(Q64(o[0] + (150 << 64)), Q64(o[1] + (10 << 64))), "b: a la altura de a, 140 a la derecha");
        assert_eq!(c.p(2).y.0 - c.p(1).y.0, 70 << 64);
        // Escrito y vuelto a leer: las mismas relaciones y los mismos anclajes.
        let mut w = String::new();
        escribir(c, &prog, &mut w).unwrap();
        let d = croquis();
        leer(&w, d).unwrap();
        assert_eq!(d.n_restricciones, c.n_restricciones, "{w}");
        for i in 0..c.n_restricciones {
            assert_eq!(d.restricciones[i].tipo, c.restricciones[i].tipo);
        }
        for i in 0..c.n_puntos {
            assert_eq!((d.puntos[i].p, d.puntos[i].fijo), (c.puntos[i].p, c.puntos[i].fijo), "punto {i}\n{w}");
        }
    }

    const OBLICUO: &str = "CW 1
BLOQUE 200 100 20
MAYA 0 9
CARA arriba
P a 0 0
P b 30 40
P c 10 0
P d 30 26
P e 50 0
P f 58 6
P m 15 20
R a b
R c d
R e f
PARALELO a b c d
D c d 33
ANGULO a b e f -23.5
D e f 10
MEDIO m a b
FIJO a
FIJO b
FIJO c
FIJO e
";

    #[test]
    fn lo_oblicuo_se_escribe_y_se_resuelve() {
        let c = croquis();
        let prog = leer(OBLICUO, c).unwrap();
        let s = crate::pruebas::nuevo::<crate::Resolutor>();
        assert_eq!(s.resolver(c), crate::Resultado::Resuelto);
        let (bien, casi, total) = c.exacto();
        assert_eq!(bien + casi, total, "todas exactas o a un redondeo");
        assert_eq!(total, 5);
        // El ángulo, escrito en grados y vuelto a leer, da los mismos bits.
        let mut w = String::new();
        escribir(c, &prog, &mut w).unwrap();
        let d = croquis();
        leer(&w, d).unwrap();
        for i in 0..c.n_restricciones {
            assert_eq!(d.restricciones[i].tipo, c.restricciones[i].tipo, "{w}");
        }
        for i in 0..c.n_puntos {
            assert_eq!((d.puntos[i].p, d.puntos[i].fijo), (c.puntos[i].p, c.puntos[i].fijo), "punto {i}\n{w}");
        }
    }

    const CON_HERRAMIENTAS: &str = "CW 1
BLOQUE 600 400 18
MAYA 0 10
CAMBIO manual
CARA arriba
CAPA contorno
HERRAMIENTA 3
COMPENSA izquierda
GIRO 18000
AVANCE 1200
PROF 6
P a 10 10
P b 100 10
R a b
HERRAMIENTA 5
COMPENSA no
AVANCE 800.5
PROF 6
P c 10 50
P d 100 50
R c d
CAPA perforado
HERRAMIENTA 8
GIRO 0
AVANCE 0
PROF 18
P o 50 80
AGUJERO o
HERRAMIENTA 0
CAPA grabado
PROF 1
R a c
";

    #[test]
    fn las_herramientas_del_setup_por_capa() {
        let c = croquis();
        let prog = leer(CON_HERRAMIENTAS, c).unwrap();
        assert_eq!(prog.cambio, Cambio::Manual);
        let aj = |e: usize| prog.ajuste(c.entidades[e].capa);
        assert_eq!(aj(0), Ajuste { operacion: Operacion::Contorno, prof: Q64::de_entero(-6), herramienta: 3, compensa: Compensa::Izquierda, giro: 18000, avance: Q64::de_entero(1200) });
        assert_eq!(aj(1), Ajuste { operacion: Operacion::Contorno, prof: Q64::de_entero(-6), herramienta: 5, compensa: Compensa::No, giro: 18000, avance: Q64::de_fraccion(1601, 2) });
        assert_eq!(aj(2), Ajuste { operacion: Operacion::Perforado, prof: Q64::de_entero(-18), herramienta: 8, compensa: Compensa::No, giro: 0, avance: Q64::CERO });
        assert_eq!(aj(3), Ajuste { operacion: Operacion::Grabado, prof: Q64::de_entero(-1), ..Ajuste::INICIAL });
        assert_ne!(c.entidades[0].capa, c.entidades[1].capa, "misma operación y profundidad, otra herramienta: otra capa");
        // Las órdenes sueltas no dejan capas sin usar.
        assert_eq!(c.n_capas, 1 + 4, "la de siempre y una por ajuste usado");
        // Escrito y vuelto a leer: los mismos ajustes.
        let mut w = String::new();
        escribir(c, &prog, &mut w).unwrap();
        let d = croquis();
        let prog2 = leer(&w, d).unwrap();
        assert_eq!(prog2.cambio, Cambio::Manual, "{w}");
        for e in 0..c.n_entidades {
            assert_eq!(prog2.ajuste(d.entidades[e].capa), aj(e), "entidad {e}\n{w}");
        }
    }

    #[test]
    fn los_errores_dicen_la_linea() {
        let c = croquis();
        assert_eq!(leer("CW 1\nBLOQUE 1 2\n", c), Err(ErrorW { linea: 2, que: "número" }));
        assert_eq!(leer("CW 1\nR a b\n", c), Err(ErrorW { linea: 2, que: "punto sin definir" }));
        assert_eq!(leer("BLOQUE 1 2 3\n", c), Err(ErrorW { linea: 1, que: "falta la cabecera CW 1" }));
        assert_eq!(leer("CW 1\nCARA techo\n", c).unwrap_err().linea, 2);
    }
}
