//! **Hablar con la IA local** (Ollama, en esta máquina: 127.0.0.1:11434). Nada sale de la
//! computadora. El IDE arma el pedido y lee la respuesta; la conexión la hace `main` (como con
//! git), así todo esto se prueba sin red.
//!
//! - El pedido va en HTTP/1.0: la respuesta llega entera, sin partes, y termina al cerrarse.
//! - La respuesta del chat es una línea JSON por pedazo (`{"message":{"content":"…"},"done":…}`):
//!   [`Lector`] separa las líneas y saca el texto, que va llegando de a poco.
//! - Del JSON solo se lee lo que hace falta (un texto por su clave), sin armar nada en memoria.

/// Dónde escucha la IA local.
pub const IP: [u8; 4] = [127, 0, 0, 1];
pub const PUERTO: u16 = 11434;
/// El modelo si no se eligió otro.
pub const MODELO_INICIAL: &str = "qwen2.5:7b";
/// Lo más largo de una línea de la respuesta (la lista de modelos viene en una sola).
pub const MAX_LINEA: usize = 64 * 1024;
/// Cuánto contexto usa el modelo (en piezas de texto; lo de Ollama sin decir nada es poco).
pub const CONTEXTO: u32 = 8192;
/// Lo más que se manda del archivo abierto (bytes).
pub const MAX_ARCHIVO: usize = 12 * 1024;
/// Los bytes del pedido, de la línea que se está leyendo y de la conversación.
pub const BYTES_PEDIDO: usize = 128 * 1024;
pub const BYTES_CONVERSACION: usize = 128 * 1024;
/// Todo lo de la IA junto (lo pide `main`).
pub const BYTES_IA: usize = BYTES_PEDIDO + MAX_LINEA + BYTES_CONVERSACION;

/// Lo que se le dice a la IA antes de todo: quién es y la norma de LINCAT.
pub const SISTEMA: &[u8] = "Sos el ayudante del IDE de LINCAT, un sistema libre para automatización industrial escrito en Rust. Respondé en castellano, simple y breve. La norma de LINCAT: fuera de las pruebas no hay memoria dinámica (nada de Vec, Box, String, format!, vec! ni alloc); no hay libc ni crates externos (no_std, con las llamadas al sistema de kernel::); cada pieza declara su máximo con constantes y al llegar al tope lo dice (Result o false); lo chico va en arreglos fijos y lo grande lo da quien llama (&mut [T]); los números son Q64.64 en i128 (motor::q64), nunca f32 ni f64; se referencia por número (u8, u16), no con punteros; el código y los comentarios van en castellano. Cuando des código, ponelo entre ```rust y ```."
    .as_bytes();

/// Lo que va antes del cuerpo del pedido (la cabecera HTTP).
const LUGAR_CABECERA: usize = 192;

/// Escribe en un arreglo fijo; si no entra, lo anota (`lleno`) y deja de escribir.
pub struct Escritura<'b> {
    pub b: &'b mut [u8],
    pub n: usize,
    pub lleno: bool,
}

impl Escritura<'_> {
    pub fn poner(&mut self, t: &[u8]) {
        if self.lleno || self.n + t.len() > self.b.len() {
            self.lleno = true;
            return;
        }
        self.b[self.n..self.n + t.len()].copy_from_slice(t);
        self.n += t.len();
    }

    /// Un texto dentro de un JSON: entre comillas y con lo especial escapado.
    pub fn texto_json(&mut self, t: &[u8]) {
        self.poner(b"\"");
        let mut desde = 0;
        for (i, &c) in t.iter().enumerate() {
            let esc: &[u8] = match c {
                b'"' => b"\\\"",
                b'\\' => b"\\\\",
                b'\n' => b"\\n",
                b'\r' => b"\\r",
                b'\t' => b"\\t",
                0..=0x1F => b"",
                _ => continue,
            };
            self.poner(&t[desde..i]);
            if esc.is_empty() {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                self.poner(&[b'\\', b'u', b'0', b'0', HEX[(c >> 4) as usize], HEX[(c & 15) as usize]]);
            } else {
                self.poner(esc);
            }
            desde = i + 1;
        }
        self.poner(&t[desde..]);
        self.poner(b"\"");
    }
}

/// Quién habla en un mensaje.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Rol {
    Sistema,
    Usuario,
    Asistente,
}

impl Rol {
    const fn nombre(self) -> &'static [u8] {
        match self {
            Rol::Sistema => b"system",
            Rol::Usuario => b"user",
            Rol::Asistente => b"assistant",
        }
    }
}

/// Arma el pedido HTTP del chat en `buf`: el modelo y los mensajes (cada uno hecho de partes que
/// se juntan). La respuesta viene de a pedazos. `None` si no entra.
pub fn armar_chat(buf: &mut [u8], modelo: &str, mensajes: &[(Rol, &[&[u8]])]) -> Option<usize> {
    if buf.len() <= LUGAR_CABECERA {
        return None;
    }
    // El cuerpo primero (después del lugar de la cabecera), para saber cuánto mide.
    let (cab, cuerpo) = buf.split_at_mut(LUGAR_CABECERA);
    let mut w = Escritura { b: cuerpo, n: 0, lleno: false };
    w.poner(b"{\"model\":");
    w.texto_json(modelo.as_bytes());
    w.poner(b",\"stream\":true,\"think\":false,\"options\":{\"num_ctx\":");
    let mut num = [0u8; 12];
    let k = rustgraph_texto::u32_a_dec(CONTEXTO, &mut num);
    w.poner(&num[..k]);
    w.poner(b"},\"messages\":[");
    for (i, (rol, partes)) in mensajes.iter().enumerate() {
        if i > 0 {
            w.poner(b",");
        }
        w.poner(b"{\"role\":\"");
        w.poner(rol.nombre());
        w.poner(b"\",\"content\":\"");
        // Las partes, juntas en un solo texto (sin las comillas de cada una).
        for p in partes.iter() {
            let antes = w.n;
            w.texto_json(p);
            if !w.lleno {
                w.b.copy_within(antes + 1..w.n - 1, antes);
                w.n -= 2;
            }
        }
        w.poner(b"\"}");
    }
    w.poner(b"]}");
    if w.lleno {
        return None;
    }
    let largo = w.n;
    let mut c = [0u8; LUGAR_CABECERA];
    let mut wc = crate::Escritor { b: &mut c, n: 0 };
    let _ = core::fmt::Write::write_fmt(&mut wc, format_args!("POST /api/chat HTTP/1.0\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {largo}\r\n\r\n"));
    let nc = wc.n;
    cab[..nc].copy_from_slice(&c[..nc]);
    buf.copy_within(LUGAR_CABECERA..LUGAR_CABECERA + largo, nc);
    Some(nc + largo)
}

/// El pedido de la lista de modelos instalados.
pub const PEDIDO_MODELOS: &[u8] = b"GET /api/tags HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n";

/// Lee un texto JSON que empieza en `t[i]` (en la comilla) y lo da sin escapes a `f`, de a
/// pedazos. Devuelve dónde terminó (después de la comilla de cierre).
fn leer_texto(t: &[u8], mut i: usize, f: &mut dyn FnMut(&[u8])) -> Option<usize> {
    if t.get(i) != Some(&b'"') {
        return None;
    }
    i += 1;
    let mut desde = i;
    let mut alto: Option<u32> = None; // la primera mitad de un par \ud83d\ude00
    while i < t.len() {
        match t[i] {
            b'"' => {
                f(&t[desde..i]);
                return Some(i + 1);
            }
            b'\\' => {
                f(&t[desde..i]);
                let e = *t.get(i + 1)?;
                i += 2;
                let simple: Option<u8> = match e {
                    b'n' => Some(b'\n'),
                    b't' => Some(b'\t'),
                    b'r' => Some(b'\r'),
                    b'b' => Some(8),
                    b'f' => Some(12),
                    b'"' | b'\\' | b'/' => Some(e),
                    b'u' => None,
                    _ => return None,
                };
                if let Some(c) = simple {
                    f(&[c]);
                } else {
                    let h = core::str::from_utf8(t.get(i..i + 4)?).ok()?;
                    let v = u32::from_str_radix(h, 16).ok()?;
                    i += 4;
                    let c = match (alto.take(), v) {
                        (None, 0xD800..=0xDBFF) => {
                            alto = Some(v);
                            None
                        }
                        (Some(a), 0xDC00..=0xDFFF) => char::from_u32(0x10000 + ((a - 0xD800) << 10) + (v - 0xDC00)),
                        (_, v) => char::from_u32(v),
                    };
                    if let Some(c) = c {
                        let mut b = [0u8; 4];
                        f(c.encode_utf8(&mut b).as_bytes());
                    }
                }
                desde = i;
            }
            _ => i += 1,
        }
    }
    None
}

/// El valor de texto de la clave `clave` (la primera vez que aparece en `t`), a `f`. `false` si no
/// está.
pub fn texto_de(t: &[u8], clave: &[u8], f: &mut dyn FnMut(&[u8])) -> bool {
    let Some(i) = buscar_clave(t, clave, 0) else { return false };
    leer_texto(t, i, f).is_some()
}

/// Dónde empieza el valor de la clave `"clave":` en `t`, desde `desde`.
fn buscar_clave(t: &[u8], clave: &[u8], desde: usize) -> Option<usize> {
    let mut i = desde;
    while i + clave.len() + 2 <= t.len() {
        if t[i] == b'"' && t[i + 1..].starts_with(clave) && t.get(i + 1 + clave.len()) == Some(&b'"') {
            let mut j = i + 2 + clave.len();
            while t.get(j).is_some_and(|c| c.is_ascii_whitespace()) {
                j += 1;
            }
            if t.get(j) == Some(&b':') {
                j += 1;
                while t.get(j).is_some_and(|c| c.is_ascii_whitespace()) {
                    j += 1;
                }
                return Some(j);
            }
        }
        i += 1;
    }
    None
}

/// Cada valor de la clave `clave` en `t` (por ejemplo, los `name` de la lista de modelos).
pub fn cada_texto(t: &[u8], clave: &[u8], f: &mut dyn FnMut(&[u8])) {
    let mut i = 0;
    while let Some(j) = buscar_clave(t, clave, i) {
        let mut v = [0u8; 256];
        let mut n = 0;
        let fin = leer_texto(t, j, &mut |p| {
            let m = p.len().min(v.len() - n);
            v[n..n + m].copy_from_slice(&p[..m]);
            n += m;
        });
        match fin {
            Some(k) => {
                f(&v[..n]);
                i = k;
            }
            None => i = j + 1,
        }
    }
}

/// Lo que va saliendo de la respuesta.
#[derive(Debug, PartialEq, Eq)]
pub enum Pedazo<'a> {
    /// Un pedazo del texto de la respuesta.
    Texto(&'a [u8]),
    /// Una línea entera (para la lista de modelos).
    Linea(&'a [u8]),
    /// Terminó (`"done":true`).
    Hecho,
    /// La IA contestó un error (el texto) o el HTTP no fue 200.
    Error(&'a [u8]),
}

/// Lee la respuesta HTTP a medida que llega: salta la cabecera, mira el código y separa las
/// líneas del cuerpo. La línea en curso se guarda en `linea` (la da quien llama).
pub struct Lector<'l> {
    linea: &'l mut [u8],
    n: usize,
    en_cabecera: bool,
    codigo: u16,
    /// Una línea no entró (se descartó).
    pub cortado: bool,
}

impl<'l> Lector<'l> {
    pub fn nuevo(linea: &'l mut [u8]) -> Self {
        Lector { linea, n: 0, en_cabecera: true, codigo: 0, cortado: false }
    }

    pub fn empezar(&mut self) {
        self.n = 0;
        self.en_cabecera = true;
        self.codigo = 0;
        self.cortado = false;
    }

    /// El código HTTP (0 si todavía no llegó).
    pub const fn codigo(&self) -> u16 {
        self.codigo
    }

    /// Lo que llegó; cada pedazo de texto, línea, fin o error, a `f`.
    pub fn recibir(&mut self, mut datos: &[u8], f: &mut dyn FnMut(Pedazo)) {
        while !datos.is_empty() {
            let (fin, salto) = match datos.iter().position(|&c| c == b'\n') {
                Some(p) => (p, true),
                None => (datos.len(), false),
            };
            let parte = &datos[..fin];
            if self.n + parte.len() <= self.linea.len() {
                self.linea[self.n..self.n + parte.len()].copy_from_slice(parte);
                self.n += parte.len();
            } else {
                self.cortado = true;
                self.n = self.linea.len() + 1; // marca: esta línea no se usa
            }
            datos = &datos[(fin + salto as usize).min(datos.len())..];
            if salto {
                let n = core::mem::take(&mut self.n);
                if n <= self.linea.len() {
                    self.linea_entera(n, f);
                }
            }
        }
    }

    /// Lo que quede al cerrarse la conexión (una última línea sin salto).
    pub fn terminar(&mut self, f: &mut dyn FnMut(Pedazo)) {
        let n = core::mem::take(&mut self.n);
        if n > 0 && n <= self.linea.len() {
            self.linea_entera(n, f);
        }
    }

    fn linea_entera(&mut self, n: usize, f: &mut dyn FnMut(Pedazo)) {
        let l = self.linea[..n].strip_suffix(b"\r").unwrap_or(&self.linea[..n]);
        if self.en_cabecera {
            if l.is_empty() {
                self.en_cabecera = false;
            } else if l.starts_with(b"HTTP/") {
                // «HTTP/1.0 200 OK»
                self.codigo = l.split(|&c| c == b' ').nth(1).and_then(|c| core::str::from_utf8(c).ok()).and_then(|c| c.parse().ok()).unwrap_or(0);
            }
            return;
        }
        if l.is_empty() {
            return;
        }
        if self.codigo != 200 || buscar_clave(l, b"error", 0).is_some() {
            let mut e = [0u8; 300];
            let mut k = 0;
            if !texto_de(l, b"error", &mut |p| {
                let m = p.len().min(e.len() - k);
                e[k..k + m].copy_from_slice(&p[..m]);
                k += m;
            }) {
                let m = l.len().min(e.len());
                e[..m].copy_from_slice(&l[..m]);
                k = m;
            }
            f(Pedazo::Error(&e[..k]));
            return;
        }
        f(Pedazo::Linea(l));
        if let Some(i) = buscar_clave(l, b"message", 0) {
            if let Some(j) = buscar_clave(l, b"content", i) {
                let _ = leer_texto(l, j, &mut |p| {
                    if !p.is_empty() {
                        f(Pedazo::Texto(p));
                    }
                });
            }
        }
        if let Some(i) = buscar_clave(l, b"done", 0) {
            if l[i..].starts_with(b"true") {
                f(Pedazo::Hecho);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::string::String;
    use std::vec;
    use std::vec::Vec;

    #[test]
    fn el_pedido_del_chat_es_json_valido() {
        let mut buf = vec![0u8; 4096];
        let sistema: &[&[u8]] = &[b"Sos un ayudante."];
        let usuario: &[&[u8]] = &["Archivo: src/a.rs\n```\nlet s = \"hola\";\t// ñ\n```\n".as_bytes(), b"\xc2\xbfQu\xc3\xa9 hace?"];
        let n = armar_chat(&mut buf, "qwen2.5:7b", &[(Rol::Sistema, sistema), (Rol::Usuario, usuario)]).unwrap();
        let t = String::from_utf8(buf[..n].to_vec()).unwrap();
        let (cab, cuerpo) = t.split_once("\r\n\r\n").unwrap();
        assert!(cab.starts_with("POST /api/chat HTTP/1.0\r\n"));
        assert!(cab.ends_with(&std::format!("Content-Length: {}", cuerpo.len())));
        assert_eq!(
            cuerpo,
            r#"{"model":"qwen2.5:7b","stream":true,"think":false,"options":{"num_ctx":8192},"messages":[{"role":"system","content":"Sos un ayudante."},{"role":"user","content":"Archivo: src/a.rs\n```\nlet s = \"hola\";\t// ñ\n```\n¿Qué hace?"}]}"#
        );
        // Lo que no entra se dice.
        assert_eq!(armar_chat(&mut buf[..300], "m", &[(Rol::Usuario, &[&[b'x'; 200][..]])]), None);
    }

    fn leer(respuesta: &[u8], de_a: usize) -> (u16, String, bool, Vec<String>) {
        let mut linea = vec![0u8; 256];
        let mut l = Lector::nuevo(&mut linea);
        let (mut texto, mut hecho, mut errores) = (Vec::new(), false, Vec::new());
        let mut f = |p: Pedazo| match p {
            Pedazo::Texto(t) => texto.extend_from_slice(t),
            Pedazo::Hecho => hecho = true,
            Pedazo::Error(e) => errores.push(String::from_utf8(e.to_vec()).unwrap()),
            Pedazo::Linea(_) => {}
        };
        for parte in respuesta.chunks(de_a) {
            l.recibir(parte, &mut f);
        }
        l.terminar(&mut f);
        (l.codigo(), String::from_utf8(texto).unwrap(), hecho, errores)
    }

    #[test]
    fn la_respuesta_llega_de_a_pedazos() {
        let r = b"HTTP/1.0 200 OK\r\nContent-Type: application/x-ndjson\r\n\r\n{\"model\":\"m\",\"message\":{\"role\":\"assistant\",\"content\":\"\\u00a1Ho\"},\"done\":false}\n{\"message\":{\"role\":\"assistant\",\"content\":\"la \\\"mundo\\\"\\n\\ud83d\\ude00\"},\"done\":false}\n{\"message\":{\"content\":\"\"},\"done\":true,\"done_reason\":\"stop\"}\n";
        // Llegue de a 1, de a 7 o entero, da lo mismo.
        for de_a in [1, 7, r.len()] {
            assert_eq!(leer(r, de_a), (200, String::from("¡Hola \"mundo\"\n😀"), true, Vec::new()));
        }
    }

    #[test]
    fn los_errores_y_los_modelos() {
        let r = b"HTTP/1.0 404 Not Found\r\n\r\n{\"error\":\"model 'x' not found\"}";
        assert_eq!(leer(r, 5).3, ["model 'x' not found"]);
        let r = b"HTTP/1.0 500 Internal\r\n\r\nalgo raro\n";
        assert_eq!(leer(r, 100).3, ["algo raro"]);
        // La lista de modelos.
        let t = br#"{"models":[{"name":"qwen3.5:9b","model":"qwen3.5:9b"},{"name":"gemma4:12b"}]}"#;
        let mut v = Vec::new();
        cada_texto(t, b"name", &mut |n| v.push(String::from_utf8(n.to_vec()).unwrap()));
        assert_eq!(v, ["qwen3.5:9b", "gemma4:12b"]);
    }
}
