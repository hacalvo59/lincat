//! Lo que se escribe para el relieve de un contorno: la altura y, en palabras, la forma, la
//! mezcla, la base y el ángulo. Por ejemplo «5 domo», «3 plano sumar», «2 ángulo 30 restar» o
//! «4 domo base 1». Lo que no se dice queda como estaba (o como el último relieve).
//!
//! «v» (o «en v») es el tallado en V por la línea del medio; el número, si va, es su tope
//! («v», «v 4»).
//!
//! «imagen» (o «foto») levanta el contorno con la imagen en grises del sketch (se elige con el
//! botón Imagen); «invertida» la da vuelta (lo oscuro, alto) y «normal» la deja derecha.

use croquis::tallado::{MezclaRelieve, Relieve, TipoForma};
use crate::config::TextoFijo;
use motor::q64::Q64;

/// Lee `t` sobre `base`: devuelve el relieve o el motivo por el que no se entiende.
pub fn leer(t: &str, base: Relieve) -> Result<Relieve, &'static str> {
    let mut r = base;
    let mut altura = false;
    let mut en_v = false;
    let mut palabras = t.split(|c: char| c.is_whitespace()).filter(|p| !p.is_empty()).peekable();
    let numero = |p: &str| {
        let mut b = [0u8; 32];
        let n = p.len().min(b.len());
        b[..n].copy_from_slice(&p.as_bytes()[..n]);
        for x in &mut b[..n] {
            if *x == b',' {
                *x = b'.';
            }
        }
        Q64::leer(&b[..n])
    };
    while let Some(p) = palabras.next() {
        if let Some(v) = numero(p) {
            if altura {
                return Err("sobra un número: la altura va una sola vez (el ángulo va tras «ángulo» y la base tras «base»)");
            }
            r.altura = v;
            altura = true;
            continue;
        }
        let mut minus = [0u8; 16];
        let pal = minusculas(p, &mut minus);
        match pal {
            "domo" | "redondo" => r.forma = TipoForma::Domo,
            "plano" | "plana" => r.forma = TipoForma::Plano,
            "v" => {
                r.forma = TipoForma::EnV;
                en_v = true;
            }
            "imagen" | "foto" => r.forma = TipoForma::Imagen,
            // La inversión es de la imagen del sketch (ver `invertir`).
            "invertida" | "invertir" | "negativo" | "normal" => {}
            // «en v»: el «en» no dice nada.
            "en" if palabras.peek().is_some_and(|q| q.eq_ignore_ascii_case("v")) => {}
            "angulo" | "ángulo" => {
                r.forma = TipoForma::Angulo;
                if let Some(v) = palabras.peek().and_then(|q| numero(q)) {
                    r.angulo = v;
                    palabras.next();
                }
                if r.angulo <= Q64::CERO {
                    r.angulo = Q64::de_entero(45);
                }
            }
            "base" => match palabras.next().and_then(numero) {
                Some(v) => r.base = v,
                None => return Err("tras «base» va un número (mm)"),
            },
            "sumar" | "suma" => r.mezcla = MezclaRelieve::Sumar,
            "restar" | "resta" | "tallar" => r.mezcla = MezclaRelieve::Restar,
            "mayor" | "alta" | "alto" => r.mezcla = MezclaRelieve::Mayor,
            "menor" | "baja" | "bajo" => r.mezcla = MezclaRelieve::Menor,
            _ => return Err("no se entiende: escribí la altura y, si querés, domo, plano, ángulo N o imagen; sumar, restar, mayor o menor; base N (o «v» para el tallado en V)"),
        }
    }
    // En V sin número: sin tope propio (el de la operación).
    if en_v && !altura {
        r.altura = Q64::CERO;
    }
    if !altura && t.trim().is_empty() {
        return Err("escribí la altura (mm)");
    }
    r.validar().map_err(|e| match e {
        croquis::tallado::ErrorRelieveCroquis::Angulo => "el ángulo tiene que ser mayor que 0° y menor que 90°",
        _ => "la altura no puede ser negativa",
    })?;
    Ok(r)
}

/// Si `t` dice cómo va la imagen: «invertida» (o «invertir», «negativo») o «normal».
pub fn invertir(t: &str) -> Option<bool> {
    let mut r = None;
    for p in t.split(|c: char| c.is_whitespace()).filter(|p| !p.is_empty()) {
        let mut minus = [0u8; 16];
        match minusculas(p, &mut minus) {
            "invertida" | "invertir" | "negativo" => r = Some(true),
            "normal" => r = Some(false),
            _ => {}
        }
    }
    r
}

fn minusculas<'b>(p: &str, b: &'b mut [u8; 16]) -> &'b str {
    let mut n = 0;
    for ch in p.chars() {
        let mut u = [0u8; 4];
        let s = ch.to_lowercase().next().unwrap_or(ch).encode_utf8(&mut u);
        if n + s.len() > b.len() {
            return "";
        }
        b[n..n + s.len()].copy_from_slice(s.as_bytes());
        n += s.len();
    }
    core::str::from_utf8(&b[..n]).unwrap_or("")
}

/// El relieve escrito como se lee: «5 domo mayor», «2 ángulo 30 restar base 1».
pub fn texto(r: &Relieve) -> TextoFijo<64> {
    let mut t: TextoFijo<64> = TextoFijo::vacio();
    let mut b = [0u8; 48];
    if r.forma == TipoForma::EnV {
        // «v» o «v 4» (el tope).
        t.agregar("v");
        if r.altura > Q64::CERO {
            t.agregar(" ");
            t.agregar(r.altura.escribir_corto(3, &mut b));
        }
        return t;
    }
    t.agregar(r.altura.escribir_corto(3, &mut b));
    t.agregar(" ");
    match r.forma {
        TipoForma::Domo => t.agregar("domo"),
        TipoForma::Plano => t.agregar("plano"),
        TipoForma::Angulo => {
            t.agregar("ángulo ");
            t.agregar(r.angulo.escribir_corto(3, &mut b));
        }
        TipoForma::Imagen => t.agregar("imagen"),
        TipoForma::EnV => {}
    }
    t.agregar(" ");
    t.agregar(r.mezcla.clave());
    if r.base != Q64::CERO {
        t.agregar(" base ");
        t.agregar(r.base.escribir_corto(3, &mut b));
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    const DE_FABRICA: Relieve = Relieve { semilla: 0, forma: TipoForma::Domo, mezcla: MezclaRelieve::Mayor, viva: true, altura: Q64::de_entero(5), base: Q64::CERO, angulo: Q64::de_entero(45) };

    #[test]
    fn leer_y_escribir() {
        let r = leer("3", DE_FABRICA).unwrap();
        assert_eq!((r.altura, r.forma, r.mezcla), (Q64::de_entero(3), TipoForma::Domo, MezclaRelieve::Mayor));
        let r = leer("2,5 Ángulo 30 restar base 1", DE_FABRICA).unwrap();
        assert_eq!((r.altura, r.forma, r.angulo, r.mezcla, r.base), (Q64::de_fraccion(5, 2), TipoForma::Angulo, Q64::de_entero(30), MezclaRelieve::Restar, Q64::UNO));
        assert_eq!(texto(&r).como_str(), "2.5 ángulo 30 restar base 1");
        assert_eq!(leer(texto(&r).como_str(), DE_FABRICA), Ok(r), "lo escrito se vuelve a leer igual");
        assert_eq!(leer("plano sumar", DE_FABRICA).map(|r| (r.altura, r.forma)), Ok((Q64::de_entero(5), TipoForma::Plano)), "sin altura queda la de antes");
        assert!(leer("", DE_FABRICA).is_err());
        assert!(leer("3 4", DE_FABRICA).is_err());
        assert!(leer("3 cono", DE_FABRICA).is_err());
        assert!(leer("3 base", DE_FABRICA).is_err());
        assert!(leer("-1", DE_FABRICA).is_err());
        assert!(leer("2 angulo 95", DE_FABRICA).unwrap_err().contains("ángulo"));
        // El tallado en V: sin número, sin tope propio; con número, ese tope.
        let v = leer("v", DE_FABRICA).unwrap();
        assert_eq!((v.forma, v.altura), (TipoForma::EnV, Q64::CERO));
        assert_eq!(texto(&v).como_str(), "v");
        let v = leer("En V 4", DE_FABRICA).unwrap();
        assert_eq!((v.forma, v.altura), (TipoForma::EnV, Q64::de_entero(4)));
        assert_eq!(texto(&v).como_str(), "v 4");
        assert_eq!(leer(texto(&v).como_str(), DE_FABRICA), Ok(v));
        assert_eq!(leer("5 domo", v).map(|r| r.forma), Ok(TipoForma::Domo), "de V a domo");
    }
}
