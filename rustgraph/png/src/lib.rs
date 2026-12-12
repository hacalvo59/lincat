//! Encoder PNG mínimo, sin dependencias externas.
//!
//! Escribe PNG válidos (color type 2 = RGB, 8 bits por canal) usando bloques
//! DEFLATE "stored" (sin compresión), que el formato permite nativamente.
//! Esto da archivos más grandes que un PNG comprimido, pero cero dependencias
//! y funciona desde `std`.
//!
//! Uso:
//! ```ignore
//! use rustgraph_png::guardar_png;
//! let pixeles: &[u32] = &[0xFF0000, 0x00FF00, 0x0000FF]; // 0x00RRGGBB
//! guardar_png("salida.png", 3, 1, pixeles).unwrap();
//! ```
//!
//! Cada `u32` se interpreta como 0x00RRGGBB (el byte alto se ignora).

use std::fs::File;
use std::io::{BufWriter, Write};

// ──────────────────────────────────────────────────────────────────────────
// CRC32 (tabla estática, polinomio 0xEDB88320 reflected)
// ──────────────────────────────────────────────────────────────────────────

const CRC_TAB: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut j = 0;
        while j < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            j += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
};

fn crc32(datos: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in datos {
        crc = CRC_TAB[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

// ──────────────────────────────────────────────────────────────────────────
// Chunks PNG
// ──────────────────────────────────────────────────────────────────────────

fn chunk(tipo: &[u8; 4], datos: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let len = (datos.len() as u32).to_be_bytes();
    out.extend_from_slice(&len);
    out.extend_from_slice(tipo);
    out.extend_from_slice(datos);
    let crc_datos = [tipo.as_slice(), datos].concat();
    out.extend_from_slice(&crc32(&crc_datos).to_be_bytes());
    out
}

fn ihdr(ancho: u32, alto: u32) -> Vec<u8> {
    let mut d = Vec::with_capacity(13);
    d.extend_from_slice(&ancho.to_be_bytes());
    d.extend_from_slice(&alto.to_be_bytes());
    d.push(8);  // profundidad de bits
    d.push(2);  // color type: RGB
    d.push(0);  // compresión
    d.push(0);  // filtro
    d.push(0);  // entrelazado
    chunk(b"IHDR", &d)
}

fn iend() -> Vec<u8> {
    chunk(b"IEND", &[])
}

// ──────────────────────────────────────────────────────────────────────────
// DEFLATE stored blocks (sin compresión) + contenedor zlib (RFC 1950)
// ──────────────────────────────────────────────────────────────────────────

/// Codifica `datos` en bloques DEFLATE stored. Devuelve los bytes comprimidos
/// (que son los datos crudos con encabezados de bloque).
fn deflate_stored(datos: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pos = 0;
    let total = datos.len();
    while pos < total {
        let restante = total - pos;
        let final_bloque = restante <= 65535;
        let len = if final_bloque { restante as u16 } else { 65535u16 };
        let nlen = (!len) as u16;

        // Byte de control: BFINAL (bit 0) + BTYPE = 00 (bits 1-2 = 00)
        // BFINAL en bit 0, BTYPE en bits 1-2 = 00 → byte = 0x00 o 0x01
        let bfinal: u8 = if final_bloque { 1 } else { 0 };
        out.push(bfinal);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&nlen.to_le_bytes());
        out.extend_from_slice(&datos[pos..pos + len as usize]);
        pos += len as usize;
    }
    out
}

/// Adler-32 (RFC 1950): checksum de los datos crudos de un stream zlib.
fn adler32(datos: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let (mut a, mut b) = (1u32, 0u32);
    for &x in datos {
        a = (a + x as u32) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

/// Empaqueta DEFLATE stored en un stream zlib: cabecera + bloques + Adler-32.
/// PNG exige que IDAT sea un stream zlib completo; DEFLATE crudo queda
/// inlegible para decodificadores estrictos.
fn zlib_stored(datos: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(datos.len() + 64);
    out.push(0x78); // CMF: deflate, ventana de 32 KiB
    out.push(0x01); // FLG: (0x78·256 + 0x01) % 31 == 0, sin diccionario
    out.extend_from_slice(&deflate_stored(datos));
    out.extend_from_slice(&adler32(datos).to_be_bytes());
    out
}

/// Construye los datos IDAT: cada línea de la imagen lleva un byte de filtro
/// (0 = sin filtro) seguido de los píxeles RGB de esa línea.
fn idat(ancho: u32, alto: u32, pixeles: &[u32]) -> Vec<u8> {
    let mut linea = Vec::with_capacity((ancho as usize) * 3 + 1);
    let mut todo = Vec::new();

    for y in 0..alto {
        linea.clear();
        linea.push(0); // filtro: ninguno
        let base = (y as usize) * (ancho as usize);
        for x in 0..ancho {
            let p = pixeles[base + x as usize];
            linea.push(((p >> 16) & 0xFF) as u8); // R
            linea.push(((p >> 8) & 0xFF) as u8);  // G
            linea.push((p & 0xFF) as u8);         // B
        }
        todo.extend_from_slice(&linea);
    }

    zlib_stored(&todo)
}

// ──────────────────────────────────────────────────────────────────────────
// API pública
// ──────────────────────────────────────────────────────────────────────────

/// Guarda un buffer de píxeles como archivo PNG.
///
/// `pixeles` debe tener exactamente `ancho * alto` elementos, ordenados de
/// arriba hacia abajo y de izquierda a derecha. Cada `u32` es 0x00RRGGBB.
pub fn guardar_png(ruta: &str, ancho: u32, alto: u32, pixeles: &[u32]) -> Result<(), String> {
    if (pixeles.len() as u32) != ancho * alto {
        return Err(format!(
            "pixeles: {} != ancho*alto: {}",
            pixeles.len(),
            ancho * alto
        ));
    }

    let mut archivo = BufWriter::new(
        File::create(ruta).map_err(|e| format!("no se pudo crear {ruta}: {e}"))?,
    );

    // Firma PNG
    archivo
        .write_all(&[137, 80, 78, 71, 13, 10, 26, 10])
        .map_err(|e| format!("error escribiendo firma: {e}"))?;

    // IHDR
    archivo
        .write_all(&ihdr(ancho, alto))
        .map_err(|e| format!("error escribiendo IHDR: {e}"))?;

    // IDAT
    let idat_bytes = idat(ancho, alto, pixeles);
    archivo
        .write_all(&chunk(b"IDAT", &idat_bytes))
        .map_err(|e| format!("error escribiendo IDAT: {e}"))?;

    // IEND
    archivo
        .write_all(&iend())
        .map_err(|e| format!("error escribiendo IEND: {e}"))?;

    archivo.flush().map_err(|e| format!("error flusheando: {e}"))?;
    Ok(())
}

/// Guarda una `Surface` como PNG. Lee los píxeles directamente del buffer,
/// respetando el stride (solo los primeros `width` píxeles de cada fila).
pub fn guardar_surface_png(ruta: &str, s: &rustgraph_render::Surface) -> Result<(), String> {
    let (ancho, alto, stride) = (s.width(), s.height(), s.stride_px());
    if stride < ancho {
        return Err(format!("stride {stride} menor que ancho {ancho}"));
    }

    let mut fila = Vec::with_capacity(ancho as usize);
    let mut todos = Vec::with_capacity((ancho * alto) as usize);

    // SAFETY: el puntero es válido para leer stride*alto u32 durante la vida
    // de la Surface (contrato de `Surface::new`).
    let buf = unsafe { core::slice::from_raw_parts(s.puntero(), (stride * alto) as usize) };

    for y in 0..alto {
        let base = (y as usize) * (stride as usize);
        fila.clear();
        fila.extend_from_slice(&buf[base..base + ancho as usize]);
        todos.extend_from_slice(&fila);
    }

    guardar_png(ruta, ancho, alto, &todos)
}

// ──────────────────────────────────────────────────────────────────────────
// Tests
// ──────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adler32_valor_conocido() {
        // Referencia clásica (artículo de Adler-32 en Wikipedia).
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn adler32_vacio_es_uno() {
        // Datos vacíos: A = 1, B = 0.
        assert_eq!(adler32(&[]), 1);
    }

    #[test]
    fn zlib_stored_en_un_bloque() {
        let datos = [7u8; 1000];
        let z = zlib_stored(&datos);
        // Cabecera zlib.
        assert_eq!(&z[..2], &[0x78, 0x01]);
        // Único bloque stored final: control + len + ~len + datos.
        assert_eq!(z[2], 0x01, "BFINAL=1, BTYPE=00");
        let len = u16::from_le_bytes([z[3], z[4]]);
        let nlen = u16::from_le_bytes([z[5], z[6]]);
        assert_eq!(len, 1000);
        assert_eq!(nlen, !1000u16);
        assert_eq!(&z[7..1007], &datos[..]);
        // Adler-32 al final, big-endian.
        let fin = &z[z.len() - 4..];
        assert_eq!(u32::from_be_bytes([fin[0], fin[1], fin[2], fin[3]]), adler32(&datos));
        assert_eq!(z.len(), 2 + 5 + 1000 + 4);
    }

    #[test]
    fn zlib_stored_parte_en_varios_bloques() {
        // 200_000 bytes = 3 bloques de 65535 + uno final de 3395.
        let datos: std::vec::Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let z = zlib_stored(&datos);
        assert_eq!(&z[..2], &[0x78, 0x01]);
        let paso = 5 + 65535; // cabecera de bloque + datos
        assert_eq!(z[2], 0x00, "primer bloque sin BFINAL");
        assert_eq!(z[2 + paso], 0x00, "segundo bloque sin BFINAL");
        assert_eq!(z[2 + 2 * paso], 0x00, "tercer bloque sin BFINAL");
        let cuarto = 2 + 3 * paso;
        assert_eq!(z[cuarto], 0x01, "último bloque con BFINAL");
        let len = u16::from_le_bytes([z[cuarto + 1], z[cuarto + 2]]);
        assert_eq!(len, 3395);
        assert_eq!(z.len(), 2 + 3 * paso + 5 + 3395 + 4);
    }

    #[test]
    fn guardar_png_y_leer_estructura() {
        extern crate std;
        let ruta = std::env::temp_dir().join("rustgraph_png_test.png");
        let ruta = ruta.to_str().unwrap();
        let pix = [0xFF0000u32, 0x00FF00, 0x0000FF, 0xFFFFFF, 0x123456, 0xABCDEF];
        guardar_png(ruta, 3, 2, &pix).unwrap();
        let bytes = std::fs::read(ruta).unwrap();
        // Firma.
        assert_eq!(&bytes[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        // IHDR: len 13 + tipo.
        assert_eq!(&bytes[8..16], &[0, 0, 0, 13, b'I', b'H', b'D', b'R']);
        // IDAT: len (BE) + "IDAT" + stream zlib.
        let len_idat = u32::from_be_bytes([bytes[33], bytes[34], bytes[35], bytes[36]]) as usize;
        assert_eq!(&bytes[37..41], b"IDAT");
        assert_eq!(&bytes[41..43], &[0x78, 0x01], "IDAT empieza con cabecera zlib");
        // Stream: zlib(2) + bloque(5) + imagen(2 filas × (1 + 3·3) bytes) + adler(4) = 31.
        assert_eq!(len_idat, 31);
        // Último chunk es IEND: len(4) + tipo(4) + crc(4), sin datos.
        assert_eq!(&bytes[bytes.len() - 12..bytes.len() - 8], &[0, 0, 0, 0]);
        assert_eq!(&bytes[bytes.len() - 8..bytes.len() - 4], b"IEND");
        std::fs::remove_file(ruta).ok();
    }
}
