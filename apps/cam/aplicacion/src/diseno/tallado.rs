//! Lo que se escribe para el relieve de un contorno: la altura y, en palabras, la forma, la
//! mezcla, la base y el ángulo. Por ejemplo «5 domo», «3 plano sumar», «2 ángulo 30 restar» o
//! «4 domo base 1». Lo que no se dice queda como estaba (o como el último relieve).
//!
//! «v» (o «en v») es el tallado en V por la línea del medio; el número, si va, es su tope
//! («v», «v 4»).
//!
//! «imagen» (o «foto») levanta el contorno con la imagen en grises del sketch (se elige con el
//! botón Imagen); «invertida» la da vuelta (lo oscuro, alto) y «normal» la deja derecha.
//!
//! Las molduras siguen el borde con su ancho (el número de después): «3 bocel 10», «2 media caña
//! 6», «4 gola 12», «2 chaflán 5»; sin ancho (o con 0) van de borde a borde, hasta la línea del
//! medio: «3 bocel». Las texturas se repiten con su paso y su giro: «1 estrías 5»,
//! «0,5 ondas 8 giro 45», «0,4 martelado 4».

use croquis::tallado::{MezclaRelieve, Relieve, TipoForma};
use crate::config::TextoFijo;
use motor::q64::Q64;

/// Lee `t` sobre `base`: devuelve el relieve o el motivo por el que no se entiende.
pub fn leer(t: &str, base: Relieve) -> Result<Relieve, &'static str> {
    let mut r = base;
    let mut altura = false;
    let mut en_v = false;
    // El número de después de una moldura o una textura, y el giro.
    let mut paso: Option<Q64> = None;
    let mut giro: Option<Q64> = None;
    let mut angulo_dado = false;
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
                    angulo_dado = true;
                    palabras.next();
                }
            }
            "bocel" | "media" | "caña" | "cana" | "mediacaña" | "gola" | "talón" | "talon" | "chaflán" | "chaflan" | "estrías" | "estrias" | "estría" | "estria" | "ondas" | "onda" | "martelado" | "martillado" => {
                // «media caña»: el «caña» que sigue es parte del nombre.
                if pal == "media" {
                    match palabras.peek() {
                        Some(q) if q.eq_ignore_ascii_case("caña") || q.eq_ignore_ascii_case("cana") => {
                            palabras.next();
                        }
                        _ => return Err("¿media caña? Escribí «media caña» y su ancho"),
                    }
                }
                r.forma = match pal {
                    "bocel" => TipoForma::Bocel,
                    "gola" | "talón" | "talon" => TipoForma::Gola,
                    "chaflán" | "chaflan" => TipoForma::Chaflan,
                    "estrías" | "estrias" | "estría" | "estria" => TipoForma::Estrias,
                    "ondas" | "onda" => TipoForma::Ondas,
                    "martelado" | "martillado" => TipoForma::Martelado,
                    _ => TipoForma::MediaCana,
                };
                if let Some(v) = palabras.peek().and_then(|q| numero(q)) {
                    paso = Some(v);
                    palabras.next();
                }
            }
            "giro" => match palabras.next().and_then(numero) {
                Some(v) => giro = Some(v),
                None => return Err("tras «giro» van los grados"),
            },
            "base" => match palabras.next().and_then(numero) {
                Some(v) => r.base = v,
                None => return Err("tras «base» va un número (mm)"),
            },
            "sumar" | "suma" => r.mezcla = MezclaRelieve::Sumar,
            "restar" | "resta" | "tallar" => r.mezcla = MezclaRelieve::Restar,
            "mayor" | "alta" | "alto" => r.mezcla = MezclaRelieve::Mayor,
            "menor" | "baja" | "bajo" => r.mezcla = MezclaRelieve::Menor,
            _ => return Err("no se entiende: escribí la altura y, si querés, domo, plano, ángulo N, imagen, bocel N, media caña N, gola N, chaflán N, estrías N, ondas N o martelado N; sumar, restar, mayor o menor; base N (o «v»)"),
        }
    }
    // El ancho y el giro: lo dicho, o lo de antes si era de la misma clase; si no, nada.
    let misma_clase = (r.forma.es_perfil() && base.forma.es_perfil()) || (r.forma.es_textura() && base.forma.es_textura());
    r.paso = if r.forma.es_perfil() || r.forma.es_textura() { paso.unwrap_or(if misma_clase { base.paso } else { Q64::CERO }) } else { Q64::CERO };
    if r.forma.es_textura() {
        r.angulo = giro.unwrap_or(if misma_clase { base.angulo } else { Q64::CERO });
    } else if r.forma == TipoForma::Angulo && !angulo_dado && (base.forma != TipoForma::Angulo || r.angulo <= Q64::CERO) {
        r.angulo = Q64::de_entero(45);
    } else if giro.is_some() {
        return Err("el giro es de las texturas (estrías, ondas, martelado)");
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
        croquis::tallado::ErrorRelieveCroquis::Paso => "la textura necesita su paso, el número de después («1 estrías 5»)",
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
        f => {
            // Molduras y texturas: el nombre, el ancho o el paso y, si hay, el giro.
            t.agregar(f.nombre());
            // Una moldura sin ancho va de borde a borde: sin número.
            if r.paso != Q64::CERO {
                t.agregar(" ");
                t.agregar(r.paso.escribir_corto(3, &mut b));
            }
            if f.es_textura() && r.angulo != Q64::CERO {
                t.agregar(" giro ");
                t.agregar(r.angulo.escribir_corto(3, &mut b));
            }
        }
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

    const DE_FABRICA: Relieve = Relieve { semilla: 0, forma: TipoForma::Domo, mezcla: MezclaRelieve::Mayor, viva: true, altura: Q64::de_entero(5), base: Q64::CERO, angulo: Q64::de_entero(45), paso: Q64::CERO };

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

    #[test]
    fn molduras_y_texturas() {
        let b = leer("3 bocel 10", DE_FABRICA).unwrap();
        assert_eq!((b.altura, b.forma, b.paso), (Q64::de_entero(3), TipoForma::Bocel, Q64::de_entero(10)));
        assert_eq!(texto(&b).como_str(), "3 bocel 10 mayor");
        assert_eq!(leer(texto(&b).como_str(), DE_FABRICA), Ok(b));
        // De una moldura a otra queda el ancho; a otra clase, hay que decirlo.
        assert_eq!(leer("Media Caña", b).map(|r| (r.forma, r.paso)), Ok((TipoForma::MediaCana, Q64::de_entero(10))));
        assert_eq!(leer("gola 8", b).map(|r| (r.forma, r.paso)), Ok((TipoForma::Gola, Q64::de_entero(8))));
        // Sin ancho: de borde a borde.
        let c = leer("2 chaflán", DE_FABRICA).unwrap();
        assert_eq!((c.forma, c.paso), (TipoForma::Chaflan, Q64::CERO));
        assert_eq!(texto(&c).como_str(), "2 chaflán mayor");
        assert_eq!(leer("bocel 0", b).map(|r| r.paso), Ok(Q64::CERO), "con 0, de borde a borde");
        assert!(leer("estrías", b).unwrap_err().contains("paso"), "de moldura a textura no queda el ancho");
        assert!(leer("media 4", DE_FABRICA).is_err());
        let e = leer("1 estrías 5 giro 30 restar", DE_FABRICA).unwrap();
        assert_eq!((e.forma, e.paso, e.angulo, e.mezcla), (TipoForma::Estrias, Q64::de_entero(5), Q64::de_entero(30), MezclaRelieve::Restar));
        assert_eq!(texto(&e).como_str(), "1 estrías 5 giro 30 restar");
        assert_eq!(leer(texto(&e).como_str(), DE_FABRICA), Ok(e));
        assert_eq!(leer("ondas", e).map(|r| (r.forma, r.paso, r.angulo)), Ok((TipoForma::Ondas, Q64::de_entero(5), Q64::de_entero(30))));
        let m = leer("0,4 martelado 4", DE_FABRICA).unwrap();
        assert_eq!((m.forma, m.angulo), (TipoForma::Martelado, Q64::CERO), "el ángulo de fábrica no pasa a ser giro");
        assert_eq!(texto(&m).como_str(), "0.4 martelado 4 mayor");
        assert!(leer("3 domo giro 20", DE_FABRICA).is_err());
        // De una textura girada a «ángulo» sin número: 45, no el giro.
        assert_eq!(leer("2 ángulo", e).map(|r| r.angulo), Ok(Q64::de_entero(45)));
        assert_eq!(leer("5 domo", e).map(|r| r.paso), Ok(Q64::CERO));
    }
}
