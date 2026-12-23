//! Formato de archivo `.croquis`: texto, una línea por elemento, con los
//! mismos números que en memoria (los huecos de lo borrado se respetan, así
//! que no hace falta compactar para guardar).
//!
//! ```text
//! croquis 1
//! capa 0 CONTORNO
//! punto 0 0 0 fijo
//! punto 1 80 0
//! linea 0 0 1 capa 0
//! circulo 1 2 5 capa 0 construccion
//! arco 2 3 4 5 capa 0
//! suelto 3 6 capa 0
//! restriccion horizontal 0 1 @ 40 -8
//! restriccion distanciah 0 1 80 1 @ 40 -8
//! ```
//!
//! Los números se escriben con 10 decimales: vuelven exactos a Q64.

use crate::extrusion::{Direccion, Extrusion, TipoExtrusion, MAX_EXTRUSIONES};
use crate::restriccion::Tipo;
use crate::tallado::{MezclaRelieve, Relieve, TipoForma, MAX_RELIEVES};
use crate::{Croquis, Entidad, Estado, Forma, Punto, Restriccion, MAX_CAPAS, MAX_ENTIDADES, MAX_PUNTOS, MAX_RESTRICCIONES};
use core::fmt::{self, Write};
use motor::q64::{Punto2, Q64};

pub const VERSION: u32 = 1;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ErrorArchivo {
    /// Línea (desde 1); 0 = el archivo entero.
    pub linea: u32,
    pub motivo: &'static str,
}

impl fmt::Display for ErrorArchivo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.linea == 0 {
            write!(f, "croquis inválido: {}", self.motivo)
        } else {
            write!(f, "croquis inválido, línea {}: {}", self.linea, self.motivo)
        }
    }
}

// ── Escritura ────────────────────────────────────────────────────────────

/// Línea de salida de capacidad fija.
struct Linea {
    b: [u8; 256],
    n: usize,
}

impl Linea {
    const fn nueva() -> Self {
        Self { b: [0; 256], n: 0 }
    }
    fn texto(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

impl Write for Linea {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut k = s.len().min(self.b.len() - self.n);
        while !s.is_char_boundary(k) {
            k -= 1;
        }
        self.b[self.n..self.n + k].copy_from_slice(&s.as_bytes()[..k]);
        self.n += k;
        Ok(())
    }
}

/// Número exacto (10 decimales, sin ceros de más).
struct Num(Q64);

impl fmt::Display for Num {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // El decimal más corto que vuelve al mismo Q64 al leerlo.
        let mut buf = [0u8; 48];
        f.write_str(self.0.escribir_justo(&mut buf))
    }
}

/// Nombre de la restricción en el archivo y sus campos.
fn campos(t: &Tipo, w: &mut Linea) -> fmt::Result {
    match *t {
        Tipo::Nada => Ok(()),
        Tipo::Horizontal { a, b } => write!(w, "horizontal {a} {b}"),
        Tipo::Vertical { a, b } => write!(w, "vertical {a} {b}"),
        Tipo::Paralelo { e1, e2 } => write!(w, "paralelo {e1} {e2}"),
        Tipo::Perpendicular { e1, e2 } => write!(w, "perpendicular {e1} {e2}"),
        Tipo::Igual { e1, e2 } => write!(w, "igual {e1} {e2}"),
        Tipo::Tangente { e1, e2, signo } => write!(w, "tangente {e1} {e2} {signo}"),
        Tipo::Concentrico { e1, e2 } => write!(w, "concentrico {e1} {e2}"),
        Tipo::EnEntidad { p, e } => write!(w, "sobre {p} {e}"),
        Tipo::PuntoMedio { p, e } => write!(w, "puntomedio {p} {e}"),
        Tipo::Simetrico { p, q, e } => write!(w, "simetrico {p} {q} {e}"),
        Tipo::Distancia { a, b, v } => write!(w, "distancia {a} {b} {}", Num(v)),
        Tipo::DistanciaH { a, b, v, signo } => write!(w, "distanciah {a} {b} {} {signo}", Num(v)),
        Tipo::DistanciaV { a, b, v, signo } => write!(w, "distanciav {a} {b} {} {signo}", Num(v)),
        Tipo::DistanciaPuntoLinea { p, e, v, signo } => write!(w, "distancialinea {p} {e} {} {signo}", Num(v)),
        Tipo::Radio { e, v } => write!(w, "radio {e} {}", Num(v)),
        Tipo::Diametro { e, v } => write!(w, "diametro {e} {}", Num(v)),
        Tipo::Angulo { e1, e2, v } => write!(w, "angulo {e1} {e2} {}", Num(v)),
    }
}

/// Escribe el croquis, línea por línea (cada una termina en `\n`).
pub fn escribir(c: &Croquis, mut salida: impl FnMut(&[u8])) {
    let mut emitir = |args: fmt::Arguments| {
        let mut w = Linea::nueva();
        let _ = w.write_fmt(args);
        let _ = w.write_str("\n");
        salida(&w.b[..w.n]);
    };
    emitir(format_args!("croquis {VERSION}"));
    for i in 0..c.n_capas {
        emitir(format_args!("capa {i} {}", c.capa(i as u8)));
    }
    for i in 0..c.n_puntos {
        let p = c.puntos[i];
        if p.vivo {
            emitir(format_args!("punto {i} {} {}{}", Num(p.p.x), Num(p.p.y), if p.fijo { " fijo" } else { "" }));
        }
    }
    for i in 0..c.n_entidades {
        let e = c.entidades[i];
        let constr = if e.construccion { " construccion" } else { "" };
        match e.forma {
            Forma::Nada => {}
            Forma::Linea { a, b } => emitir(format_args!("linea {i} {a} {b} capa {}{constr}", e.capa)),
            Forma::Circulo { c: cc, r } => emitir(format_args!("circulo {i} {cc} {} capa {}{constr}", Num(r), e.capa)),
            Forma::Arco { c: cc, a, b } => emitir(format_args!("arco {i} {cc} {a} {b} capa {}{constr}", e.capa)),
            Forma::Punto { p } => emitir(format_args!("suelto {i} {p} capa {}{constr}", e.capa)),
            Forma::Texto { p, k } => {
                let t = &c.textos[k as usize];
                emitir(format_args!("texto {i} {p} {} {} capa {}{constr} = {}", Num(t.altura), Num(t.angulo), e.capa, t.como_str()))
            }
        }
    }
    for i in 0..c.n_restricciones {
        let r = c.restricciones[i];
        if r.tipo == Tipo::Nada {
            continue;
        }
        let mut w = Linea::nueva();
        let _ = campos(&r.tipo, &mut w);
        emitir(format_args!("restriccion {} @ {} {}", w.texto(), Num(r.pos.x), Num(r.pos.y)));
    }
    for i in 0..c.n_extrusiones {
        let x = c.extrusiones[i];
        if !x.viva {
            continue;
        }
        let tipo = match x.tipo {
            TipoExtrusion::Saliente => "saliente",
            TipoExtrusion::Corte => "corte",
        };
        let dir = match x.direccion {
            Direccion::Positiva => "positiva",
            Direccion::Negativa => "negativa",
            Direccion::Simetrica => "simetrica",
        };
        emitir(format_args!("extrusion {} {tipo} {dir} {}", x.semilla, Num(x.distancia)));
    }
    for i in 0..c.n_relieves {
        let x = c.relieves[i];
        if !x.viva {
            continue;
        }
        if x.paso != Q64::CERO {
            emitir(format_args!("relieve {} {} {} {} {} {} {}", x.semilla, x.forma.clave(), x.mezcla.clave(), Num(x.altura), Num(x.base), Num(x.angulo), Num(x.paso)));
        } else {
            emitir(format_args!("relieve {} {} {} {} {} {}", x.semilla, x.forma.clave(), x.mezcla.clave(), Num(x.altura), Num(x.base), Num(x.angulo)));
        }
    }
    if !c.imagen.ruta().is_empty() {
        emitir(format_args!("imagen {} = {}", if c.imagen.invertir { "invertida" } else { "normal" }, c.imagen.ruta()));
    }
}

// ── Lectura ──────────────────────────────────────────────────────────────

struct Palabras<'a> {
    it: core::str::SplitAsciiWhitespace<'a>,
    linea: u32,
}

impl<'a> Palabras<'a> {
    fn err(&self, motivo: &'static str) -> ErrorArchivo {
        ErrorArchivo { linea: self.linea, motivo }
    }
    fn palabra(&mut self) -> Result<&'a str, ErrorArchivo> {
        let l = self.linea;
        self.it.next().ok_or(ErrorArchivo { linea: l, motivo: "faltan datos" })
    }
    fn indice(&mut self, max: usize) -> Result<u16, ErrorArchivo> {
        let v: usize = self.palabra()?.parse().map_err(|_| self.err("número entero inválido"))?;
        if v >= max {
            return Err(self.err("número fuera de rango"));
        }
        Ok(v as u16)
    }
    fn punto(&mut self) -> Result<u16, ErrorArchivo> {
        self.indice(MAX_PUNTOS)
    }
    fn ent(&mut self) -> Result<u16, ErrorArchivo> {
        self.indice(MAX_ENTIDADES)
    }
    fn num(&mut self) -> Result<Q64, ErrorArchivo> {
        let p = self.palabra()?;
        Q64::leer(p.as_bytes()).ok_or(self.err("número inválido"))
    }
    fn signo(&mut self) -> Result<i8, ErrorArchivo> {
        match self.palabra()? {
            "1" => Ok(1),
            "-1" => Ok(-1),
            "2" => Ok(2),
            "-2" => Ok(-2),
            _ => Err(self.err("signo inválido")),
        }
    }
}

fn tipo_de(nombre: &str, w: &mut Palabras) -> Result<Tipo, ErrorArchivo> {
    Ok(match nombre {
        "horizontal" => Tipo::Horizontal { a: w.punto()?, b: w.punto()? },
        "vertical" => Tipo::Vertical { a: w.punto()?, b: w.punto()? },
        "paralelo" => Tipo::Paralelo { e1: w.ent()?, e2: w.ent()? },
        "perpendicular" => Tipo::Perpendicular { e1: w.ent()?, e2: w.ent()? },
        "igual" => Tipo::Igual { e1: w.ent()?, e2: w.ent()? },
        "tangente" => Tipo::Tangente { e1: w.ent()?, e2: w.ent()?, signo: w.signo()? },
        "concentrico" => Tipo::Concentrico { e1: w.ent()?, e2: w.ent()? },
        "sobre" => Tipo::EnEntidad { p: w.punto()?, e: w.ent()? },
        "puntomedio" => Tipo::PuntoMedio { p: w.punto()?, e: w.ent()? },
        "simetrico" => Tipo::Simetrico { p: w.punto()?, q: w.punto()?, e: w.ent()? },
        "distancia" => Tipo::Distancia { a: w.punto()?, b: w.punto()?, v: w.num()? },
        "distanciah" => Tipo::DistanciaH { a: w.punto()?, b: w.punto()?, v: w.num()?, signo: w.signo()? },
        "distanciav" => Tipo::DistanciaV { a: w.punto()?, b: w.punto()?, v: w.num()?, signo: w.signo()? },
        "distancialinea" => Tipo::DistanciaPuntoLinea { p: w.punto()?, e: w.ent()?, v: w.num()?, signo: w.signo()? },
        "radio" => Tipo::Radio { e: w.ent()?, v: w.num()? },
        "diametro" => Tipo::Diametro { e: w.ent()?, v: w.num()? },
        "angulo" => Tipo::Angulo { e1: w.ent()?, e2: w.ent()?, v: w.num()? },
        _ => return Err(w.err("restricción desconocida")),
    })
}

/// Opciones finales de una entidad: `capa N` y `construccion`.
fn opciones_entidad(w: &mut Palabras, n_capas: usize) -> Result<(u8, bool), ErrorArchivo> {
    let (mut capa, mut constr) = (0u8, false);
    while let Some(p) = w.it.next() {
        match p {
            "capa" => {
                let v = w.indice(MAX_CAPAS)?;
                if v as usize >= n_capas.max(1) {
                    return Err(w.err("capa inexistente"));
                }
                capa = v as u8;
            }
            "construccion" => constr = true,
            _ => return Err(w.err("opción desconocida")),
        }
    }
    Ok((capa, constr))
}

/// Lee un croquis. Si hay error, `c` queda vacío (con la capa por defecto).
pub fn leer(texto: &[u8], c: &mut Croquis) -> Result<(), ErrorArchivo> {
    let r = leer_en(texto, c);
    if r.is_err() {
        c.limpiar();
    }
    r
}

fn leer_en(texto: &[u8], c: &mut Croquis) -> Result<(), ErrorArchivo> {
    let texto = core::str::from_utf8(texto).map_err(|_| ErrorArchivo { linea: 0, motivo: "no es texto UTF-8" })?;
    c.limpiar();
    c.n_capas = 0;
    let mut cabecera = false;
    for (i, linea) in texto.lines().enumerate() {
        let linea = linea.trim();
        if linea.is_empty() || linea.starts_with('#') {
            continue;
        }
        let mut w = Palabras { it: linea.split_ascii_whitespace(), linea: i as u32 + 1 };
        let clave = w.palabra()?;
        if !cabecera {
            if clave != "croquis" {
                return Err(w.err("falta la cabecera «croquis 1»"));
            }
            let v: u32 = w.palabra()?.parse().map_err(|_| w.err("versión inválida"))?;
            if v > VERSION {
                return Err(w.err("versión más nueva que este programa"));
            }
            cabecera = true;
            continue;
        }
        match clave {
            "capa" => {
                let k = w.indice(MAX_CAPAS)? as usize;
                if k != c.n_capas {
                    return Err(w.err("las capas van en orden desde 0"));
                }
                // El nombre es el resto de la línea (puede tener espacios).
                let resto = linea["capa".len()..].trim_start();
                let nombre = resto.split_once(char::is_whitespace).map_or("", |(_, n)| n.trim());
                c.n_capas += 1;
                c.renombrar_capa(k as u8, nombre);
                continue; // el nombre consume el resto de la línea
            }
            "punto" => {
                let k = w.punto()? as usize;
                let p = Punto2::new(w.num()?, w.num()?);
                let fijo = match w.it.next() {
                    None => false,
                    Some("fijo") => true,
                    Some(_) => return Err(w.err("opción desconocida")),
                };
                hueco_puntos(c, k);
                if c.puntos[k].vivo {
                    return Err(w.err("punto repetido"));
                }
                c.puntos[k] = Punto { p, vivo: true, fijo, definido: false };
            }
            "imagen" => {
                // imagen normal|invertida = <ruta> (la ruta puede tener espacios).
                let Some((cabeza, ruta)) = linea.split_once(" = ") else {
                    return Err(w.err("falta « = » y la ruta de la imagen"));
                };
                let mut w = Palabras { it: cabeza.split_ascii_whitespace(), linea: w.linea };
                w.palabra()?;
                c.imagen.invertir = match w.palabra()? {
                    "normal" => false,
                    "invertida" => true,
                    _ => return Err(w.err("la imagen es «normal» o «invertida»")),
                };
                if w.it.next().is_some() {
                    return Err(w.err("sobran palabras antes de « = »"));
                }
                c.imagen.fijar_ruta(ruta.as_bytes()).map_err(|_| w.err("la ruta de la imagen no vale"))?;
                continue;
            }
            "texto" => {
                // texto <i> <p> <altura> <ángulo> capa N [construccion] = <contenido>
                let Some((cabeza, contenido)) = linea.split_once(" = ") else {
                    return Err(w.err("falta « = » y el contenido del texto"));
                };
                let mut w = Palabras { it: cabeza.split_ascii_whitespace(), linea: w.linea };
                w.palabra()?;
                let k = w.ent()? as usize;
                let p = w.punto()?;
                let (altura, angulo) = (w.num()?, w.num()?);
                let (capa, construccion) = opciones_entidad(&mut w, c.n_capas)?;
                if !punto_vivo(c, p) {
                    return Err(w.err("el texto usa un punto inexistente"));
                }
                hueco_entidades(c, k);
                if c.entidades[k].viva() {
                    return Err(w.err("entidad repetida"));
                }
                let kt = c.casilla_texto_libre().ok_or(w.err("demasiados textos"))?;
                let t = &mut c.textos[kt as usize];
                t.fijar(contenido);
                t.altura = altura.abs();
                t.angulo = angulo;
                c.entidades[k] = Entidad { forma: Forma::Texto { p, k: kt }, capa, construccion, radio_definido: false };
                continue;
            }
            "linea" | "circulo" | "arco" | "suelto" => {
                let k = w.ent()? as usize;
                let forma = match clave {
                    "linea" => Forma::Linea { a: w.punto()?, b: w.punto()? },
                    "circulo" => Forma::Circulo { c: w.punto()?, r: w.num()?.abs() },
                    "arco" => Forma::Arco { c: w.punto()?, a: w.punto()?, b: w.punto()? },
                    _ => Forma::Punto { p: w.punto()? },
                };
                let (capa, construccion) = opciones_entidad(&mut w, c.n_capas)?;
                if !forma_valida(c, forma) {
                    return Err(w.err("la figura usa un punto inexistente o repetido"));
                }
                hueco_entidades(c, k);
                if c.entidades[k].viva() {
                    return Err(w.err("entidad repetida"));
                }
                c.entidades[k] = Entidad { forma, capa, construccion, radio_definido: false };
            }
            "restriccion" => {
                let nombre = w.palabra()?;
                let tipo = tipo_de(nombre, &mut w)?;
                if w.it.next() != Some("@") {
                    return Err(w.err("falta «@ x y» (posición del texto)"));
                }
                let pos = Punto2::new(w.num()?, w.num()?);
                if c.n_restricciones >= MAX_RESTRICCIONES {
                    return Err(w.err("demasiadas restricciones"));
                }
                if !restriccion_valida(c, &tipo) {
                    return Err(w.err("la restricción usa algo inexistente"));
                }
                c.restricciones[c.n_restricciones] = Restriccion { tipo, pos };
                c.n_restricciones += 1;
            }
            "extrusion" => {
                let semilla = w.ent()?;
                let tipo = match w.palabra()? {
                    "saliente" => TipoExtrusion::Saliente,
                    "corte" => TipoExtrusion::Corte,
                    _ => return Err(w.err("tipo de extrusión desconocido")),
                };
                let direccion = match w.palabra()? {
                    "positiva" => Direccion::Positiva,
                    "negativa" => Direccion::Negativa,
                    "simetrica" => Direccion::Simetrica,
                    _ => return Err(w.err("dirección de extrusión desconocida")),
                };
                let distancia = w.num()?;
                if distancia <= Q64::CERO {
                    return Err(w.err("la distancia de la extrusión tiene que ser mayor que cero"));
                }
                if c.n_extrusiones >= MAX_EXTRUSIONES {
                    return Err(w.err("demasiadas extrusiones"));
                }
                if !entidad_viva(c, semilla) {
                    return Err(w.err("la extrusión usa una figura inexistente"));
                }
                c.extrusiones[c.n_extrusiones] = Extrusion { semilla, tipo, direccion, distancia, viva: true };
                c.n_extrusiones += 1;
            }
            "relieve" => {
                let semilla = w.ent()?;
                let forma = TipoForma::de_clave(w.palabra()?).ok_or_else(|| w.err("forma de relieve desconocida"))?;
                let mezcla = MezclaRelieve::de_clave(w.palabra()?).ok_or_else(|| w.err("mezcla de relieve desconocida"))?;
                let (altura, base, angulo) = (w.num()?, w.num()?, w.num()?);
                // El paso (molduras y texturas) es optativo: los archivos de antes no lo tienen.
                let paso = if w.it.clone().next().is_some() { w.num()? } else { Q64::CERO };
                let r = Relieve { semilla, forma, mezcla, viva: true, altura, base, angulo, paso };
                if let Err(e) = r.validar() {
                    return Err(w.err(match e {
                        crate::tallado::ErrorRelieveCroquis::Angulo => "el ángulo del relieve tiene que ser mayor que 0° y menor que 90°",
                        crate::tallado::ErrorRelieveCroquis::Paso => "la textura del relieve necesita su paso",
                        _ => "la altura del relieve no puede ser negativa",
                    }));
                }
                if c.n_relieves >= MAX_RELIEVES {
                    return Err(w.err("demasiados relieves"));
                }
                if !entidad_viva(c, semilla) {
                    return Err(w.err("el relieve usa una figura inexistente"));
                }
                c.relieves[c.n_relieves] = r;
                c.n_relieves += 1;
            }
            _ => return Err(w.err("línea desconocida")),
        }
        if w.it.next().is_some() {
            return Err(w.err("sobran datos al final"));
        }
    }
    if !cabecera {
        return Err(ErrorArchivo { linea: 0, motivo: "archivo vacío" });
    }
    if c.n_capas == 0 {
        c.agregar_capa("CONTORNO");
    }
    c.estado = Estado::Nuevo;
    Ok(())
}

/// Extiende `n_puntos` hasta incluir `k`, con los huecos muertos.
fn hueco_puntos(c: &mut Croquis, k: usize) {
    while c.n_puntos <= k {
        c.puntos[c.n_puntos] = Punto { p: Punto2::ORIGEN, vivo: false, fijo: false, definido: false };
        c.n_puntos += 1;
    }
}

fn hueco_entidades(c: &mut Croquis, k: usize) {
    while c.n_entidades <= k {
        c.entidades[c.n_entidades] = Entidad { forma: Forma::Nada, capa: 0, construccion: false, radio_definido: false };
        c.n_entidades += 1;
    }
}

fn punto_vivo(c: &Croquis, p: u16) -> bool {
    (p as usize) < c.n_puntos && c.puntos[p as usize].vivo
}

fn entidad_viva(c: &Croquis, e: u16) -> bool {
    (e as usize) < c.n_entidades && c.entidades[e as usize].viva()
}

fn forma_valida(c: &Croquis, f: Forma) -> bool {
    match f {
        Forma::Linea { a, b } => a != b && punto_vivo(c, a) && punto_vivo(c, b),
        Forma::Circulo { c: cc, .. } => punto_vivo(c, cc),
        Forma::Arco { c: cc, a, b } => a != b && a != cc && b != cc && punto_vivo(c, cc) && punto_vivo(c, a) && punto_vivo(c, b),
        Forma::Punto { p } => punto_vivo(c, p),
        Forma::Texto { p, k } => punto_vivo(c, p) && (k as usize) < crate::MAX_TEXTOS,
        Forma::Nada => false,
    }
}

fn restriccion_valida(c: &Croquis, t: &Tipo) -> bool {
    t.puntos().into_iter().flatten().all(|p| punto_vivo(c, p))
        && t.entidades().into_iter().flatten().all(|e| entidad_viva(c, e))
        && !t.degenerada()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::{croquis, pt, q};
    use crate::solver::{Resolutor, Resultado};
    extern crate std;
    use std::string::String;
    use std::vec::Vec;

    fn a_texto(c: &Croquis) -> String {
        let mut v = Vec::new();
        escribir(c, |l| v.extend_from_slice(l));
        String::from_utf8(v).unwrap()
    }

    #[test]
    fn ida_y_vuelta_exacta() {
        let c = croquis();
        c.agregar_capa("AGUJEROS Ø5");
        let a = c.agregar_punto(Punto2::new(Q64::de_fraccion(1, 3), q(-2))).unwrap();
        let b = c.agregar_punto(pt(80, 0)).unwrap();
        let borrado = c.agregar_punto(pt(5, 5)).unwrap();
        let cc = c.agregar_punto(pt(40, 20)).unwrap();
        let d = c.agregar_punto(pt(50, 20)).unwrap();
        let e = c.agregar_punto(pt(40, 30)).unwrap();
        c.puntos[a as usize].fijo = true;
        let l = c.agregar_linea(a, b, 0).unwrap();
        let k = c.agregar_circulo(cc, Q64::de_fraccion(7, 2), 1).unwrap();
        c.entidades[k as usize].construccion = true;
        let arco = c.agregar_arco(cc, d, e, 0).unwrap();
        c.agregar_punto_suelto(b, 1).unwrap();
        c.borrar_punto(borrado);
        c.agregar_restriccion(Tipo::Horizontal { a, b }, pt(40, -8));
        c.agregar_restriccion(Tipo::DistanciaH { a, b, v: Q64::de_fraccion(161, 2), signo: -1 }, pt(40, -8));
        c.agregar_restriccion(Tipo::Tangente { e1: l, e2: arco, signo: -1 }, pt(1, 1));
        c.agregar_restriccion(Tipo::Concentrico { e1: k, e2: arco }, pt(2, 2));
        let r = c.agregar_restriccion(Tipo::Radio { e: k, v: q(4) }, pt(3, 3)).unwrap();
        c.quitar_restriccion(r);
        let texto = a_texto(c);
        assert!(
            texto.starts_with("croquis 1\ncapa 0 CONTORNO\ncapa 1 AGUJEROS Ø5\npunto 0 0.3333333333333333333 -2 fijo\npunto 1 80 0\npunto 3 40 20\n"),
            "{texto}"
        );
        assert!(texto.contains("restriccion distanciah 0 1 80.5 -1 @ 40 -8\n"), "{texto}");
        assert!(!texto.contains("radio"), "lo borrado no se guarda");
        let c2 = croquis();
        leer(texto.as_bytes(), c2).unwrap();
        assert_eq!(c2.p(a), c.p(a), "exacto");
        assert!(!c2.puntos[borrado as usize].vivo, "el hueco se respeta");
        assert_eq!(c2.forma(arco), c.forma(arco));
        assert_eq!(c2.capa(1), "AGUJEROS Ø5");
        assert!(c2.entidades[k as usize].construccion);
        assert_eq!(a_texto(c2), texto, "escribir(leer(x)) = x");
    }

    #[test]
    fn textos_en_el_archivo() {
        let c = croquis();
        let g = c.agregar_capa("GRABADO").unwrap();
        let p = c.agregar_punto(pt(5, 5)).unwrap();
        let t = c.agregar_texto(p, "Pieza Nº 7 = año 2026", Q64::de_fraccion(15, 2), g).unwrap();
        c.texto_mut(t).unwrap().angulo = Q64::PI_4;
        let texto = a_texto(c);
        assert!(texto.contains("texto 0 0 7.5 0.78539816339744830963 capa 1 = Pieza Nº 7 = año 2026\n"), "{texto}");
        let c2 = croquis();
        leer(texto.as_bytes(), c2).unwrap();
        let t2 = c2.texto(t).unwrap();
        assert_eq!(t2.como_str(), "Pieza Nº 7 = año 2026");
        assert_eq!((t2.altura, t2.angulo), (Q64::de_fraccion(15, 2), c.texto(t).unwrap().angulo));
        assert_eq!(a_texto(c2), texto);
        let e = leer(b"croquis 1\npunto 0 1 2\ntexto 0 0 5 0 capa 0 HOLA\n", c2).unwrap_err();
        assert!(e.motivo.contains("contenido"), "{e}");
    }

    #[test]
    fn relieves_en_el_archivo() {
        let c = croquis();
        let cc = c.agregar_punto(pt(0, 0)).unwrap();
        let k = c.agregar_circulo(cc, q(10), 0).unwrap();
        let r = Relieve { semilla: 0, forma: TipoForma::Angulo, mezcla: MezclaRelieve::Restar, viva: true, altura: q(3), base: Q64::de_fraccion(1, 2), angulo: q(30), paso: Q64::CERO };
        c.poner_relieve(k, r).unwrap();
        let texto = a_texto(c);
        assert!(texto.contains("relieve 0 angulo restar 3 0.5 30\n"), "{texto}");
        let c2 = croquis();
        leer(texto.as_bytes(), c2).unwrap();
        assert_eq!((c2.n_relieves, c2.relieves[0]), (1, c.relieves[0]));
        assert_eq!(a_texto(c2), texto);
        let e = leer(b"croquis 1\npunto 0 0 0\ncirculo 0 0 5 capa 0\nrelieve 0 angulo sumar 1 0 95\n", c2).unwrap_err();
        assert!(e.motivo.contains("ángulo"), "{e}");
        let e = leer(b"croquis 1\npunto 0 0 0\ncirculo 0 0 5 capa 0\nrelieve 0 cono sumar 1 0 0\n", c2).unwrap_err();
        assert!(e.motivo.contains("forma"), "{e}");
    }

    #[test]
    fn molduras_y_texturas_en_el_archivo() {
        let c = croquis();
        let cc = c.agregar_punto(pt(0, 0)).unwrap();
        let k = c.agregar_circulo(cc, q(10), 0).unwrap();
        let r = Relieve { semilla: 0, forma: TipoForma::Estrias, mezcla: MezclaRelieve::Restar, viva: true, altura: q(1), base: Q64::CERO, angulo: q(30), paso: Q64::de_fraccion(5, 2) };
        c.poner_relieve(k, r).unwrap();
        let texto = a_texto(c);
        assert!(texto.contains("relieve 0 estrias restar 1 0 30 2.5\n"), "{texto}");
        let c2 = croquis();
        leer(texto.as_bytes(), c2).unwrap();
        assert_eq!(c2.relieves[0], c.relieves[0]);
        assert_eq!(a_texto(c2), texto);
        // Sin paso, una textura no vale (una moldura sí: de borde a borde); los relieves de antes
        // (sin el número) siguen leyéndose.
        let e = leer(b"croquis 1\npunto 0 0 0\ncirculo 0 0 5 capa 0\nrelieve 0 ondas sumar 1 0 0\n", c2).unwrap_err();
        assert!(e.motivo.contains("paso"), "{e}");
        leer(b"croquis 1\npunto 0 0 0\ncirculo 0 0 5 capa 0\nrelieve 0 bocel sumar 1 0 0\n", c2).unwrap();
        leer(b"croquis 1\npunto 0 0 0\ncirculo 0 0 5 capa 0\nrelieve 0 domo sumar 1 0 0\n", c2).unwrap();
        assert_eq!(c2.relieves[0].paso, Q64::CERO);
        for f in crate::tallado::FORMAS {
            assert_eq!(TipoForma::de_clave(f.clave()), Some(f));
        }
    }

    #[test]
    fn imagen_en_el_archivo() {
        let c = croquis();
        c.imagen.fijar_ruta("/home/yo/mis fotos/rosa = 2.png".as_bytes()).unwrap();
        c.imagen.invertir = true;
        let texto = a_texto(c);
        assert!(texto.contains("imagen invertida = /home/yo/mis fotos/rosa = 2.png\n"), "{texto}");
        let c2 = croquis();
        leer(texto.as_bytes(), c2).unwrap();
        assert_eq!(c2.imagen, c.imagen);
        assert_eq!(a_texto(c2), texto);
        let e = leer(b"croquis 1\nimagen gris = /a.png\n", c2).unwrap_err();
        assert!(e.motivo.contains("invertida"), "{e}");
        let e = leer(b"croquis 1\nimagen normal\n", c2).unwrap_err();
        assert!(e.motivo.contains("ruta"), "{e}");
        // Sin la línea, sin imagen (no queda la del archivo de antes).
        leer(b"croquis 1\n", c2).unwrap();
        assert_eq!(c2.imagen.ruta(), "");
    }

    #[test]
    fn extrusiones_en_el_archivo() {
        let c = croquis();
        let cc = c.agregar_punto(pt(0, 0)).unwrap();
        let k = c.agregar_circulo(cc, q(10), 0).unwrap();
        c.extruir(k, TipoExtrusion::Saliente, Direccion::Simetrica, Q64::de_fraccion(37, 2)).unwrap();
        let texto = a_texto(c);
        assert!(texto.contains("extrusion 0 saliente simetrica 18.5\n"), "{texto}");
        let c2 = croquis();
        leer(texto.as_bytes(), c2).unwrap();
        assert_eq!(c2.extrusiones[0], c.extrusiones[0]);
        assert_eq!(c2.alturas_pieza(), Some((Q64::de_fraccion(-37, 4), Q64::de_fraccion(37, 4))));
        let e = leer(b"croquis 1\npunto 0 0 0\ncirculo 0 0 5 capa 0\nextrusion 0 saliente arriba 5\n", c2).unwrap_err();
        assert!(e.motivo.contains("dirección"), "{e}");
    }

    #[test]
    fn errores_con_linea() {
        let c = croquis();
        let e = leer(b"croquis 1\npunto 0 1 2\nlinea 0 0 7 capa 0\n", c).unwrap_err();
        assert_eq!((e.linea, e.motivo), (3, "la figura usa un punto inexistente o repetido"));
        assert_eq!(c.n_entidades, 0, "queda vacío");
        let e = leer(b"croquis 9\n", c).unwrap_err();
        assert_eq!(e.motivo, "versión más nueva que este programa");
        let e = leer(b"# hola\n\npunto 0 1 2\n", c).unwrap_err();
        assert_eq!(e.linea, 3);
        let e = leer(b"croquis 1\npunto 0 1 2\npunto 1 3 4\nrestriccion horizontal 0 1\n", c).unwrap_err();
        assert!(e.motivo.contains("@"), "{e}");
        let e = leer(b"croquis 1\npunto 0 1 x\n", c).unwrap_err();
        assert_eq!(std::format!("{e}"), "croquis inválido, línea 2: número inválido");
        let e = leer(b"croquis 1\npunto 0 1 2\nrestriccion radio 4 3 @ 0 0\n", c).unwrap_err();
        assert_eq!(e.motivo, "la restricción usa algo inexistente");
        assert!(leer(b"", c).is_err());
    }

    #[test]
    fn se_resuelve_igual_despues_de_leer() {
        let c = croquis();
        let a = c.agregar_punto(pt(0, 0)).unwrap();
        let b = c.agregar_punto(pt(9, 1)).unwrap();
        c.agregar_linea(a, b, 0).unwrap();
        c.puntos[a as usize].fijo = true;
        c.agregar_restriccion(Tipo::Horizontal { a, b }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Distancia { a, b, v: q(25) }, Punto2::ORIGEN);
        let c2 = croquis();
        leer(a_texto(c).as_bytes(), c2).unwrap();
        let r = crate::pruebas::nuevo::<Resolutor>();
        assert_eq!(r.resolver(c2), Resultado::Resuelto);
        assert_eq!(c2.estado, Estado::Definido);
        assert!((c2.p(b).x - q(25)).abs() < Q64::de_fraccion(1, 10_000));
    }
}
