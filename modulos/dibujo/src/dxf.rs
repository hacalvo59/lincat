//! Lector de DXF en texto (ASCII), en streaming y sin alloc.
//!
//! Lee la sección ENTITIES y entrega cada figura como `Elemento` (recta, arco
//! o círculo) a una función; las polilíneas se parten en sus tramos (los
//! "bulge" se convierten en arcos). Entidades: LINE, ARC, CIRCLE, LWPOLYLINE,
//! POLYLINE/VERTEX/SEQEND y POINT. Unidades por `$INSUNITS` (se pasa todo a
//! mm). Respeta la extrusión invertida (eje Z −1) que generan algunos CAD.
//! Lo no soportado (SPLINE, ELLIPSE, INSERT de bloques, TEXT…) se cuenta en
//! `InfoDxf::ignoradas` para avisar al usuario.

use crate::contorno::{Elemento, Figura};
use fijos::nombre::Nombre;
use core::fmt;
use motor::q64::{Punto2, Q64};

/// Resultado de la lectura.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct InfoDxf {
    pub entidades: u32,
    pub elementos: u32,
    pub puntos: u32,
    /// Entidades de tipos no soportados (SPLINE, ELLIPSE, INSERT, TEXT…).
    pub ignoradas: u32,
    /// Factor aplicado para pasar a mm (1, 25,4, 10…).
    pub unidad_a_mm: Q64,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoErrorDxf {
    /// Código de grupo que no es un número.
    CodigoInvalido,
    /// Valor numérico ilegible.
    NumeroInvalido { codigo: i32 },
    /// El archivo termina en medio de un par código/valor.
    Truncado,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ErrorDxf {
    pub linea: u32,
    pub tipo: TipoErrorDxf,
}

impl fmt::Display for ErrorDxf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DXF, línea {}: ", self.linea)?;
        match self.tipo {
            TipoErrorDxf::CodigoInvalido => write!(f, "código de grupo inválido"),
            TipoErrorDxf::NumeroInvalido { codigo } => write!(f, "número inválido en el código {codigo}"),
            TipoErrorDxf::Truncado => write!(f, "el archivo está cortado"),
        }
    }
}

/// Lo que entrega el lector.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ItemDxf {
    Figura(Elemento),
    /// Punto suelto (agujeros a perforar).
    Punto { p: Punto2, capa: Nombre, entidad: u32 },
}

/// Lee un número DXF ("12.5", "-1.2E-3", " 7").
fn numero(v: &[u8]) -> Option<Q64> {
    let v = v.trim_ascii();
    let (mant, exp) = match v.iter().position(|&c| c == b'e' || c == b'E') {
        Some(i) => (&v[..i], core::str::from_utf8(&v[i + 1..]).ok()?.parse::<i32>().ok()?),
        None => (v, 0),
    };
    let mut x = Q64::leer(mant)?;
    if exp.abs() > 12 {
        return if exp < 0 { Some(Q64::CERO) } else { None };
    }
    for _ in 0..exp.max(0) {
        x = x * Q64::de_entero(10);
    }
    for _ in 0..(-exp).max(0) {
        x = x / Q64::de_entero(10);
    }
    Some(x)
}

/// Pares (código, valor) del archivo.
struct Pares<'a> {
    texto: &'a [u8],
    pos: usize,
    linea: u32,
}

impl<'a> Pares<'a> {
    fn linea_cruda(&mut self) -> Option<&'a [u8]> {
        if self.pos >= self.texto.len() {
            return None;
        }
        let resto = &self.texto[self.pos..];
        let fin = resto.iter().position(|&c| c == b'\n').unwrap_or(resto.len());
        self.pos += fin + 1;
        self.linea += 1;
        let l = &resto[..fin];
        Some(l.strip_suffix(b"\r").unwrap_or(l))
    }

    fn siguiente(&mut self) -> Option<Result<(i32, &'a [u8]), ErrorDxf>> {
        let c = self.linea_cruda()?;
        let linea = self.linea;
        let codigo = match core::str::from_utf8(c).ok().and_then(|s| s.trim().parse::<i32>().ok()) {
            Some(c) => c,
            None => return Some(Err(ErrorDxf { linea, tipo: TipoErrorDxf::CodigoInvalido })),
        };
        match self.linea_cruda() {
            Some(v) => Some(Ok((codigo, v))),
            None => Some(Err(ErrorDxf { linea, tipo: TipoErrorDxf::Truncado })),
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Tipo {
    Ninguno,
    Linea,
    Arco,
    Circulo,
    LwPolilinea,
    Polilinea,
    Vertice,
    FinSecuencia,
    Punto,
    Otro,
}

/// Datos acumulados de la entidad en curso.
struct Entidad {
    tipo: Tipo,
    capa: Nombre,
    p10: Punto2,
    p11: Punto2,
    r40: Q64,
    a50: Q64,
    a51: Q64,
    banderas70: i64,
    bulge42: Q64,
    extrusion_z_negativa: bool,
    /// LWPOLYLINE: vértice anterior (punto, bulge) y primero.
    previo: Option<(Punto2, Q64)>,
    primero: Option<Punto2>,
    /// Hay un vértice de LWPOLYLINE leído (10) esperando su 20/42.
    vertice_abierto: bool,
}

impl Entidad {
    const fn nueva() -> Self {
        Self {
            tipo: Tipo::Ninguno,
            capa: Nombre::VACIO,
            p10: Punto2::ORIGEN,
            p11: Punto2::ORIGEN,
            r40: Q64::CERO,
            a50: Q64::CERO,
            a51: Q64::CERO,
            banderas70: 0,
            bulge42: Q64::CERO,
            extrusion_z_negativa: false,
            previo: None,
            primero: None,
            vertice_abierto: false,
        }
    }
}

/// Tramo de polilínea de `a` a `b` con `bulge` (tan(θ/4), positivo = antihorario).
fn tramo(a: Punto2, b: Punto2, bulge: Q64) -> Option<Figura> {
    if a.cerca(&b, Q64::de_fraccion(1, 1_000_000)) {
        return None;
    }
    if bulge.abs() < Q64::de_fraccion(1, 1_000_000) {
        return Some(Figura::Linea { a, b });
    }
    // θ = 4·atan(bulge); centro = medio + normal_izq · cuerda·(1 − b²)/(4b)
    let theta = Q64::atan2(bulge, Q64::UNO) * Q64::de_entero(4);
    let cuerda = b - a;
    let medio = a + cuerda.escalar(Q64::MEDIO);
    let k = (Q64::UNO - bulge * bulge) / (bulge * Q64::de_entero(4));
    let c = medio + cuerda.izquierda().escalar(k);
    let r = (a - c).longitud();
    Some(Figura::Arco { c, r, ang: (a - c).angulo(), barrido: theta })
}

/// Lee el DXF y entrega cada figura o punto a `f`.
pub fn leer(texto: &[u8], mut f: impl FnMut(ItemDxf)) -> Result<InfoDxf, ErrorDxf> {
    let mut pares = Pares { texto, pos: 0, linea: 0 };
    let mut info = InfoDxf { unidad_a_mm: Q64::UNO, ..InfoDxf::default() };
    let mut seccion_entidades = false;
    let mut leyendo_seccion = false;
    let mut variable_unidades = false;
    let mut e = Entidad::nueva();
    // POLYLINE antigua: (capa, cerrada, primero, previo con bulge, extrusión).
    let mut poli: Option<(Nombre, bool, Option<Punto2>, Option<(Punto2, Q64)>, bool)> = None;
    let mut n_entidad: u32 = 0;
    let escala = |p: Punto2, u: Q64| Punto2::new(p.x * u, p.y * u);

    // Emite lo acumulado de la entidad que termina.
    let terminar = |e: &mut Entidad, poli: &mut Option<(Nombre, bool, Option<Punto2>, Option<(Punto2, Q64)>, bool)>, info: &mut InfoDxf, n: u32, f: &mut dyn FnMut(ItemDxf)| {
        let u = info.unidad_a_mm;
        let espejo = |p: Punto2, neg: bool| if neg { Punto2::new(-p.x, p.y) } else { p };
        let mut emitir = |fig: Figura, capa: Nombre, info: &mut InfoDxf| {
            info.elementos += 1;
            f(ItemDxf::Figura(Elemento { figura: fig, capa, entidad: n }));
        };
        match e.tipo {
            Tipo::Linea => {
                let (a, b) = (escala(e.p10, u), escala(e.p11, u));
                if !a.cerca(&b, Q64::de_fraccion(1, 1_000_000)) {
                    emitir(Figura::Linea { a, b }, e.capa, info);
                }
            }
            Tipo::Arco | Tipo::Circulo => {
                let r = e.r40 * u;
                let c = escala(e.p10, u);
                let (ang, mut barrido) = if e.tipo == Tipo::Circulo {
                    (Q64::CERO, Q64::TAU)
                } else {
                    let a0 = e.a50.mul_div(Q64::PI, Q64::de_entero(180));
                    let mut a1 = e.a51.mul_div(Q64::PI, Q64::de_entero(180));
                    while a1 <= a0 {
                        a1 += Q64::TAU;
                    }
                    while a1 - a0 > Q64::TAU {
                        a1 -= Q64::TAU;
                    }
                    (a0, a1 - a0)
                };
                let (mut c, mut ang) = (c, ang);
                if e.extrusion_z_negativa {
                    // Espejo en X del sistema del objeto: el sentido se invierte.
                    c = espejo(c, true);
                    ang = Q64::PI - ang;
                    barrido = -barrido;
                }
                if r > Q64::CERO {
                    emitir(Figura::Arco { c, r, ang, barrido }, e.capa, info);
                }
            }
            Tipo::LwPolilinea => {
                let neg = e.extrusion_z_negativa;
                if e.banderas70 & 1 != 0 {
                    if let (Some((pv, bv)), Some(p0)) = (e.previo, e.primero) {
                        let (a, b) = (espejo(escala(pv, u), neg), espejo(escala(p0, u), neg));
                        if let Some(fig) = tramo(a, b, if neg { -bv } else { bv }) {
                            emitir(fig, e.capa, info);
                        }
                    }
                }
            }
            Tipo::Polilinea => {
                *poli = Some((e.capa, e.banderas70 & 1 != 0, None, None, e.extrusion_z_negativa));
            }
            Tipo::Vertice => {
                if let Some((capa, _, primero, previo, neg)) = poli.as_mut() {
                    let p = e.p10;
                    if let Some((pv, bv)) = *previo {
                        let (a, b) = (espejo(escala(pv, u), *neg), espejo(escala(p, u), *neg));
                        if let Some(fig) = tramo(a, b, if *neg { -bv } else { bv }) {
                            emitir(fig, *capa, info);
                        }
                    } else {
                        *primero = Some(p);
                    }
                    *previo = Some((p, e.bulge42));
                }
            }
            Tipo::FinSecuencia => {
                if let Some((capa, cerrada, Some(p0), Some((pv, bv)), neg)) = poli.take() {
                    if cerrada {
                        let (a, b) = (espejo(escala(pv, u), neg), espejo(escala(p0, u), neg));
                        if let Some(fig) = tramo(a, b, if neg { -bv } else { bv }) {
                            emitir(fig, capa, info);
                        }
                    }
                }
            }
            Tipo::Punto => {
                info.puntos += 1;
                f(ItemDxf::Punto { p: escala(e.p10, u), capa: e.capa, entidad: n });
            }
            Tipo::Otro => info.ignoradas += 1,
            Tipo::Ninguno => {}
        }
        *e = Entidad::nueva();
    };

    while let Some(par) = pares.siguiente() {
        let (codigo, valor) = par?;
        let linea = pares.linea;
        let num = |v: &[u8]| numero(v).ok_or(ErrorDxf { linea, tipo: TipoErrorDxf::NumeroInvalido { codigo } });
        let texto_v = valor.trim_ascii();
        if codigo == 0 {
            if seccion_entidades {
                terminar(&mut e, &mut poli, &mut info, n_entidad, &mut f);
            }
            match texto_v {
                b"SECTION" => leyendo_seccion = true,
                b"ENDSEC" => seccion_entidades = false,
                b"EOF" => break,
                tipo if seccion_entidades => {
                    n_entidad += 1;
                    info.entidades += 1;
                    e.tipo = match tipo {
                        b"LINE" => Tipo::Linea,
                        b"ARC" => Tipo::Arco,
                        b"CIRCLE" => Tipo::Circulo,
                        b"LWPOLYLINE" => Tipo::LwPolilinea,
                        b"POLYLINE" => Tipo::Polilinea,
                        b"VERTEX" => {
                            info.entidades -= 1; // parte de la POLYLINE
                            Tipo::Vertice
                        }
                        b"SEQEND" => {
                            info.entidades -= 1;
                            Tipo::FinSecuencia
                        }
                        b"POINT" => Tipo::Punto,
                        _ => Tipo::Otro,
                    };
                }
                _ => {}
            }
            continue;
        }
        if leyendo_seccion && codigo == 2 {
            seccion_entidades = texto_v == b"ENTITIES";
            leyendo_seccion = false;
            continue;
        }
        // Encabezado: unidades.
        if !seccion_entidades {
            if codigo == 9 {
                variable_unidades = texto_v == b"$INSUNITS";
            } else if codigo == 70 && variable_unidades {
                info.unidad_a_mm = match num(valor)?.redondear() {
                    1 => Q64::de_fraccion(254, 10),
                    2 => Q64::de_fraccion(3048, 10), // pie
                    5 => Q64::de_entero(10),
                    6 => Q64::de_entero(1000),
                    _ => Q64::UNO,
                };
                variable_unidades = false;
            }
            continue;
        }
        match codigo {
            8 => e.capa = Nombre::nuevo(core::str::from_utf8(texto_v).unwrap_or("")),
            10 => {
                let x = num(valor)?;
                if e.tipo == Tipo::LwPolilinea {
                    // Nuevo vértice: cerrar el anterior.
                    lw_vertice(&mut e, &mut info, n_entidad, &mut f);
                    e.vertice_abierto = true;
                    e.bulge42 = Q64::CERO;
                }
                e.p10.x = x;
            }
            20 => e.p10.y = num(valor)?,
            11 => e.p11.x = num(valor)?,
            21 => e.p11.y = num(valor)?,
            40 => e.r40 = num(valor)?,
            42 => e.bulge42 = num(valor)?,
            50 => e.a50 = num(valor)?,
            51 => e.a51 = num(valor)?,
            70 => e.banderas70 = num(valor)?.redondear(),
            230 => e.extrusion_z_negativa = num(valor)? < Q64::CERO,
            _ => {}
        }
        // Al terminar la entidad LWPOLYLINE (código 0 siguiente) se cierra el
        // último vértice: se hace en `terminar` vía `lw_vertice`.
        if e.tipo == Tipo::LwPolilinea && pares_proximo_es_cero(&pares) && e.vertice_abierto {
            lw_vertice(&mut e, &mut info, n_entidad, &mut f);
        }
    }
    if seccion_entidades {
        terminar(&mut e, &mut poli, &mut info, n_entidad, &mut f);
    }
    Ok(info)
}

/// ¿El próximo código de grupo es 0 (empieza otra entidad)?
fn pares_proximo_es_cero(p: &Pares) -> bool {
    let resto = &p.texto[p.pos.min(p.texto.len())..];
    let fin = resto.iter().position(|&c| c == b'\n').unwrap_or(resto.len());
    resto[..fin].trim_ascii() == b"0"
}

/// Cierra el vértice abierto de una LWPOLYLINE: emite el tramo desde el anterior.
fn lw_vertice(e: &mut Entidad, info: &mut InfoDxf, n: u32, f: &mut impl FnMut(ItemDxf)) {
    if !e.vertice_abierto {
        return;
    }
    e.vertice_abierto = false;
    let p = e.p10;
    let u = info.unidad_a_mm;
    let neg = e.extrusion_z_negativa;
    let conv = |q: Punto2| {
        let q = Punto2::new(q.x * u, q.y * u);
        if neg { Punto2::new(-q.x, q.y) } else { q }
    };
    if let Some((pv, bv)) = e.previo {
        if let Some(fig) = tramo(conv(pv), conv(p), if neg { -bv } else { bv }) {
            info.elementos += 1;
            f(ItemDxf::Figura(Elemento { figura: fig, capa: e.capa, entidad: n }));
        }
    } else {
        e.primero = Some(p);
    }
    e.previo = Some((p, e.bulge42));
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    fn leer_todo(t: &str) -> (InfoDxf, Vec<ItemDxf>) {
        let mut v = Vec::new();
        let info = leer(t.as_bytes(), |i| v.push(i)).unwrap();
        (info, v)
    }
    fn figuras(v: &[ItemDxf]) -> Vec<Figura> {
        v.iter().filter_map(|i| if let ItemDxf::Figura(e) = i { Some(e.figura) } else { None }).collect()
    }
    fn p(x: i64, y: i64) -> Punto2 {
        Punto2::de_enteros(x, y)
    }
    fn cerca_p(a: Punto2, b: Punto2) -> bool {
        a.cerca(&b, Q64::de_fraccion(1, 100_000))
    }

    /// DXF mínimo con una entidad por tipo (pares código/valor por línea).
    fn dxf(entidades: &str, unidades: i32) -> std::string::String {
        std::format!("  0\nSECTION\n  2\nHEADER\n  9\n$INSUNITS\n 70\n{unidades}\n  0\nENDSEC\n  0\nSECTION\n  2\nENTITIES\n{entidades}  0\nENDSEC\n  0\nEOF\n")
    }

    #[test]
    fn linea_arco_circulo_punto() {
        let t = dxf(
            "  0\nLINE\n  8\nCONTORNO\n 10\n0.0\n 20\n0.0\n 11\n100.0\n 21\n0.0\n\
             \x20 0\nARC\n  8\nCONTORNO\n 10\n50\n 20\n0\n 40\n50\n 50\n0\n 51\n180\n\
             \x20 0\nCIRCLE\n  8\nAGUJEROS\n 10\n50\n 20\n20\n 40\n5\n\
             \x20 0\nPOINT\n  8\nAGUJEROS\n 10\n10\n 20\n10\n\
             \x20 0\nSPLINE\n  8\nX\n",
            4,
        );
        let (info, v) = leer_todo(&t);
        assert_eq!((info.entidades, info.elementos, info.puntos, info.ignoradas), (5, 3, 1, 1));
        let f = figuras(&v);
        assert_eq!(f[0], Figura::Linea { a: p(0, 0), b: p(100, 0) });
        // ARC de 0° a 180° antihorario: de (100,0) a (0,0) por arriba.
        assert!(cerca_p(f[1].inicio(), p(100, 0)) && cerca_p(f[1].fin(), p(0, 0)));
        let Figura::Arco { barrido, .. } = f[1] else { panic!() };
        assert_eq!(barrido, Q64::PI);
        assert!(f[2].es_circulo());
        let ItemDxf::Punto { p: pt, capa, .. } = v[3] else { panic!() };
        assert_eq!((pt, capa.como_str()), (p(10, 10), "AGUJEROS"));
        let ItemDxf::Figura(e) = v[0] else { panic!() };
        assert_eq!(e.capa.como_str(), "CONTORNO");
    }

    #[test]
    fn lwpolyline_cerrada_con_bulge_y_pulgadas() {
        // Cuadrado de 1" con el lado de arriba como semicírculo (bulge 1).
        let t = dxf(
            "  0\nLWPOLYLINE\n  8\nPIEZA\n 90\n4\n 70\n1\n 10\n0\n 20\n0\n 10\n1\n 20\n0\n 10\n1\n 20\n1\n 42\n1.0\n 10\n0\n 20\n1\n",
            1,
        );
        let (info, v) = leer_todo(&t);
        assert_eq!(info.unidad_a_mm, Q64::de_fraccion(254, 10));
        let f = figuras(&v);
        assert_eq!(f.len(), 4, "3 tramos + el de cierre: {f:?}");
        let pulg = Q64::de_fraccion(254, 10);
        assert!(cerca_p(f[1].fin(), Punto2::new(pulg, pulg)));
        let Figura::Arco { c, r, barrido, .. } = f[2] else { panic!("{:?}", f[2]) };
        assert!(cerca_p(c, Punto2::new(pulg.mul(Q64::MEDIO), pulg)));
        assert!((r - pulg.mul(Q64::MEDIO)).abs() < Q64::de_fraccion(1, 100_000));
        assert!((barrido - Q64::PI).abs() < Q64::de_fraccion(1, 100_000));
        assert!(cerca_p(f[3].fin(), Punto2::ORIGEN), "cierra en el primer vértice");
    }

    #[test]
    fn polyline_antigua_y_extrusion_invertida() {
        let t = dxf(
            "  0\nPOLYLINE\n  8\nP\n 70\n1\n  0\nVERTEX\n 10\n0\n 20\n0\n  0\nVERTEX\n 10\n10\n 20\n0\n  0\nVERTEX\n 10\n10\n 20\n10\n  0\nSEQEND\n\
             \x20 0\nCIRCLE\n 10\n20\n 20\n0\n 40\n3\n230\n-1.0\n",
            4,
        );
        let (info, v) = leer_todo(&t);
        assert_eq!(info.entidades, 2);
        let f = figuras(&v);
        assert_eq!(f.len(), 4, "3 tramos (2 + cierre) + círculo");
        assert!(cerca_p(f[2].fin(), Punto2::ORIGEN));
        // Extrusión Z −1: el centro se espeja en X.
        let Figura::Arco { c, barrido, .. } = f[3] else { panic!() };
        assert_eq!(c, p(-20, 0));
        assert!(barrido.es_negativo());
    }

    #[test]
    fn numeros_y_errores() {
        assert_eq!(numero(b" 1.5E+2"), Some(Q64::de_entero(150)));
        assert_eq!(numero(b"-2.5e-1"), Some(Q64::de_fraccion(-1, 4)));
        assert_eq!(numero(b"abc"), None);
        let e = leer(b"  0\nSECTION\nx\nENTITIES\n", |_| {}).unwrap_err();
        assert_eq!(e.tipo, TipoErrorDxf::CodigoInvalido);
        let e = leer(b"  0\nSECTION\n  2\nENTITIES\n  0\nLINE\n 10\nmal\n", |_| {}).unwrap_err();
        assert_eq!(e, ErrorDxf { linea: 8, tipo: TipoErrorDxf::NumeroInvalido { codigo: 10 } });
        assert_eq!(leer(b"  0\nSECTION\n  2", |_| {}).unwrap_err().tipo, TipoErrorDxf::Truncado);
    }
}
