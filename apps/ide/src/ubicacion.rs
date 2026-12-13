//! **Las ubicaciones en la terminal:** lo que escriben cargo y las pruebas para decir dónde
//! está algo (`--> src/lib.rs:12:5`, `panicked at apps/ide/src/tests.rs:671:5:`). Con
//! Ctrl+clic encima, el IDE abre ese archivo en esa línea.

/// Una ubicación dentro de un renglón de texto (una columna por byte).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Ubicacion {
    /// Las columnas que ocupa todo («src/lib.rs:12:5»).
    pub desde: u16,
    pub hasta: u16,
    /// Dónde termina la ruta (las columnas `desde..fin_ruta`).
    pub fin_ruta: u16,
    /// La línea (1 = la primera) y la columna (1 = la primera; 0 si no la dice).
    pub linea: u32,
    pub columna: u32,
}

fn de_ruta(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b'/' | b'~' | b'+')
}

/// Lee un número desde `i`: (valor, dónde terminó). `None` si no hay o es demasiado grande.
fn numero(t: &[u8], mut i: usize) -> Option<(u32, usize)> {
    let ini = i;
    let mut v: u32 = 0;
    while i < t.len() && t[i].is_ascii_digit() {
        v = v.checked_mul(10)?.checked_add((t[i] - b'0') as u32)?;
        i += 1;
    }
    (i > ini).then_some((v, i))
}

/// La ubicación que cubre la columna `col` del renglón `t`, si hay una. Una ruta es algo con
/// un punto (la extensión) seguido de `:línea` y, si está, `:columna`.
pub fn en(t: &[u8], col: usize) -> Option<Ubicacion> {
    let mut i = 0;
    while i < t.len() {
        if !de_ruta(t[i]) {
            i += 1;
            continue;
        }
        let ini = i;
        while i < t.len() && de_ruta(t[i]) {
            i += 1;
        }
        let fin_ruta = i;
        let ruta = &t[ini..fin_ruta];
        // El nombre del archivo tiene que tener extensión (no «error[E0308]:» ni «12:5»).
        let nombre = &ruta[ruta.iter().rposition(|&c| c == b'/').map_or(0, |p| p + 1)..];
        let con_extension = nombre.iter().skip(1).any(|&c| c == b'.') && !nombre.ends_with(b".");
        if !con_extension || i >= t.len() || t[i] != b':' {
            continue;
        }
        let Some((linea, mut j)) = numero(t, i + 1) else { continue };
        let mut columna = 0;
        if j < t.len() && t[j] == b':' {
            if let Some((c, k)) = numero(t, j + 1) {
                columna = c;
                j = k;
            }
        }
        i = j;
        if linea == 0 || j > u16::MAX as usize {
            continue;
        }
        if (ini..j).contains(&col) {
            return Some(Ubicacion { desde: ini as u16, hasta: j as u16, fin_ruta: fin_ruta as u16, linea, columna });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ruta<'a>(t: &'a [u8], u: &Ubicacion) -> &'a [u8] {
        &t[u.desde as usize..u.fin_ruta as usize]
    }

    #[test]
    fn lo_que_escriben_cargo_y_las_pruebas() {
        let t = b"   --> apps/ide/src/lib.rs:1741:29";
        let u = en(t, 10).unwrap();
        assert_eq!((ruta(t, &u), u.linea, u.columna, u.hasta as usize), (&b"apps/ide/src/lib.rs"[..], 1741, 29, t.len()));
        assert_eq!(en(t, 3), None, "fuera de la ruta");
        assert_eq!(en(t, 34), None);
        let t = b"thread 'x' panicked at apps/ide/src/tests.rs:671:5:";
        let u = en(t, 30).unwrap();
        assert_eq!((ruta(t, &u), u.linea, u.columna), (&b"apps/ide/src/tests.rs"[..], 671, 5));
        assert_eq!(en(t, t.len() - 1), None, "el «:» final no es parte");
        // Solo la línea; rutas absolutas; varias en el mismo renglón.
        let t = b"/home/x/a.toml:3 y src/b.rs:9:1";
        assert_eq!(en(t, 0).map(|u| (u.linea, u.columna)), Some((3, 0)));
        let u = en(t, 20).unwrap();
        assert_eq!((ruta(t, &u), u.linea), (&b"src/b.rs"[..], 9));
    }

    #[test]
    fn lo_que_no_es_una_ubicacion() {
        for t in [&b"error[E0308]: mismatched types"[..], b"12:30:05 listo", b"Cargo.toml", b"version 1.2:", b"a.:3", b"x.rs:0:1", b"x.rs:99999999999"] {
            assert!((0..t.len()).all(|c| en(t, c).is_none()), "{}", core::str::from_utf8(t).unwrap());
        }
    }
}
