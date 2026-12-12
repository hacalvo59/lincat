//! Exportación a DXF (R12, milímetros): LINE, CIRCLE, ARC y POINT con su
//! capa, más la tabla de capas. La geometría de construcción no se exporta.

use crate::{Croquis, Trazo};
use core::fmt::{self, Write};
use motor::q64::{Punto2, Q64};

struct Linea {
    b: [u8; 128],
    n: usize,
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

struct Num(Q64);

impl fmt::Display for Num {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut buf = [0u8; 48];
        f.write_str(self.0.escribir_corto(6, &mut buf))
    }
}

/// Radianes → grados en [0, 360).
fn grados(a: Q64) -> Q64 {
    let mut g = a.mul_div(Q64::de_entero(180), Q64::PI);
    let vuelta = Q64::de_entero(360);
    while g.es_negativo() {
        g += vuelta;
    }
    while g >= vuelta {
        g -= vuelta;
    }
    g
}

/// Escribe el DXF del croquis.
pub fn escribir(c: &Croquis, mut salida: impl FnMut(&[u8])) {
    // Un par «código / valor» por llamada.
    let mut par = |codigo: u16, valor: fmt::Arguments| {
        let mut w = Linea { b: [0; 128], n: 0 };
        let _ = write!(w, "{codigo:>3}\n");
        let _ = w.write_fmt(valor);
        let _ = w.write_str("\n");
        salida(&w.b[..w.n]);
    };
    par(0, format_args!("SECTION"));
    par(2, format_args!("HEADER"));
    par(9, format_args!("$INSUNITS"));
    par(70, format_args!("4"));
    par(0, format_args!("ENDSEC"));
    par(0, format_args!("SECTION"));
    par(2, format_args!("TABLES"));
    par(0, format_args!("TABLE"));
    par(2, format_args!("LAYER"));
    par(70, format_args!("{}", c.n_capas));
    for i in 0..c.n_capas {
        par(0, format_args!("LAYER"));
        par(2, format_args!("{}", c.capa(i as u8)));
        par(70, format_args!("0"));
        par(62, format_args!("{}", 1 + i % 7));
        par(6, format_args!("CONTINUOUS"));
    }
    par(0, format_args!("ENDTAB"));
    par(0, format_args!("ENDSEC"));
    par(0, format_args!("SECTION"));
    par(2, format_args!("ENTITIES"));
    let xy = |par: &mut dyn FnMut(u16, fmt::Arguments), base: u16, p: Punto2| {
        par(base, format_args!("{}", Num(p.x)));
        par(base + 10, format_args!("{}", Num(p.y)));
        par(base + 20, format_args!("0"));
    };
    c.trazos(|t, capa| {
        let nombre = c.capa(capa);
        match t {
            Trazo::Linea { a, b } => {
                par(0, format_args!("LINE"));
                par(8, format_args!("{nombre}"));
                xy(&mut par, 10, a);
                xy(&mut par, 11, b);
            }
            Trazo::Arco { c: centro, r, ang, barrido } => {
                let circulo = barrido >= Q64::TAU - Q64::de_fraccion(1, 1_000_000);
                par(0, format_args!("{}", if circulo { "CIRCLE" } else { "ARC" }));
                par(8, format_args!("{nombre}"));
                xy(&mut par, 10, centro);
                par(40, format_args!("{}", Num(r)));
                if !circulo {
                    par(50, format_args!("{}", Num(grados(ang))));
                    par(51, format_args!("{}", Num(grados(ang + barrido))));
                }
            }
            Trazo::Punto(p) => {
                par(0, format_args!("POINT"));
                par(8, format_args!("{nombre}"));
                xy(&mut par, 10, p);
            }
        }
    });
    par(0, format_args!("ENDSEC"));
    par(0, format_args!("EOF"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::{croquis, pt, q};
    use dibujo::contorno::Figura;
    use dibujo::dxf::{leer, ItemDxf};
    extern crate std;
    use std::string::String;
    use std::vec::Vec;

    #[test]
    fn lo_lee_el_cam() {
        let c = croquis();
        let agujeros = c.agregar_capa("AGUJEROS").unwrap();
        let a = c.agregar_punto(pt(0, 0)).unwrap();
        let b = c.agregar_punto(pt(80, 0)).unwrap();
        c.agregar_linea(a, b, 0).unwrap();
        let cc = c.agregar_punto(pt(40, 20)).unwrap();
        c.agregar_circulo(cc, q(3), agujeros).unwrap();
        let d = c.agregar_punto(pt(50, 20)).unwrap();
        let e = c.agregar_punto(pt(30, 20)).unwrap();
        c.agregar_arco(cc, d, e, 0).unwrap(); // de 0° a 180°
        let aux = c.agregar_linea(a, cc, 0).unwrap();
        c.entidades[aux as usize].construccion = true;
        c.agregar_punto_suelto(b, agujeros).unwrap();
        let mut v = Vec::new();
        escribir(c, |l| v.extend_from_slice(l));
        let texto = String::from_utf8(v.clone()).unwrap();
        assert!(texto.contains("  0\nARC\n  8\nCONTORNO\n 10\n40\n 20\n20\n 30\n0\n 40\n10\n 50\n0\n 51\n180\n"), "{texto}");
        let mut figuras = Vec::new();
        let mut puntos = Vec::new();
        let info = leer(&v, |it| match it {
            ItemDxf::Figura(e) => figuras.push((e.figura, String::from(e.capa.como_str()))),
            ItemDxf::Punto { p, capa, .. } => puntos.push((p, String::from(capa.como_str()))),
        })
        .unwrap();
        assert_eq!(info.ignoradas, 0);
        assert_eq!(figuras.len(), 3, "la línea auxiliar no se exporta: {figuras:?}");
        assert!(matches!(figuras[0], (Figura::Linea { .. }, ref c) if c == "CONTORNO"));
        assert!(matches!(figuras[1], (Figura::Arco { r, .. }, ref c) if c == "AGUJEROS" && r == q(3)));
        assert!(figuras[1].0.es_circulo(), "círculo cerrado");
        let arco = figuras[2].0;
        assert!(arco.inicio().distancia(&pt(50, 20)) < Q64::de_fraccion(1, 1000) && arco.fin().distancia(&pt(30, 20)) < Q64::de_fraccion(1, 1000));
        assert_eq!(puntos, [(pt(80, 0), String::from("AGUJEROS"))]);
    }

    #[test]
    fn el_texto_sale_en_lineas() {
        let c = croquis();
        let g = c.agregar_capa("GRABADO").unwrap();
        let p = c.agregar_punto(pt(0, 0)).unwrap();
        c.agregar_texto(p, "Ti", q(5), g).unwrap();
        let mut v = Vec::new();
        escribir(c, |l| v.extend_from_slice(l));
        let mut lineas = 0;
        let mut circulos = 0;
        leer(&v, |it| {
            if let ItemDxf::Figura(e) = it {
                assert_eq!(e.capa.como_str(), "GRABADO");
                match e.figura {
                    Figura::Linea { .. } => lineas += 1,
                    Figura::Arco { .. } => circulos += 1,
                }
            }
        })
        .unwrap();
        assert_eq!((lineas, circulos), (3, 1), "T = 2 trazos, i = 1 y su punto");
    }

    #[test]
    fn grados_normalizados() {
        assert_eq!(grados(-Q64::PI_2).redondear(), 270);
        assert_eq!(grados(Q64::TAU + Q64::PI).redondear(), 180);
    }
}
