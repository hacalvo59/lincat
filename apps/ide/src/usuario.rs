//! **Volver a ser el usuario:** desde una consola de texto el IDE se lanza con `sudo` (la
//! pantalla y el teclado lo piden). `main` abre eso como root y enseguida vuelve a ser quien
//! lo lanzó (`SUDO_UID`, `SUDO_GID`, `SUDO_USER`), con sus grupos: así git, la terminal, cargo y
//! los archivos nuevos son del usuario, no de root.
//!
//! Acá está lo que se puede probar sin ser root: los grupos del usuario (de `/etc/group`) y el
//! número de una variable.

/// Cuántos grupos se le dan al usuario (los que no entran, no se dan).
pub const MAX_GRUPOS: usize = 64;

/// Un número decimal entero (`None` si hay otra cosa o no entra en 32 bits).
pub fn numero(b: &[u8]) -> Option<u32> {
    if b.is_empty() || b.len() > 10 {
        return None;
    }
    let mut v: u64 = 0;
    for &c in b {
        if !c.is_ascii_digit() {
            return None;
        }
        v = v * 10 + (c - b'0') as u64;
    }
    u32::try_from(v).ok()
}

/// Los grupos de `nombre`: su grupo `gid` primero y después cada línea de `/etc/group`
/// (`nombre:x:gid:miembro,miembro`) que lo tiene entre los miembros. Devuelve cuántos hay.
pub fn grupos_de(texto: &[u8], nombre: &[u8], gid: u32, grupos: &mut [u32; MAX_GRUPOS]) -> usize {
    grupos[0] = gid;
    let mut n = 1;
    for linea in texto.split(|&c| c == b'\n') {
        let mut campos = linea.split(|&c| c == b':');
        let (_, _, Some(g), Some(miembros)) = (campos.next(), campos.next(), campos.next(), campos.next()) else { continue };
        let Some(g) = numero(g) else { continue };
        let es_miembro = miembros.split(|&c| c == b',').any(|m| m.trim_ascii() == nombre);
        if es_miembro && !grupos[..n].contains(&g) && n < MAX_GRUPOS {
            grupos[n] = g;
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_grupos_del_usuario() {
        let texto = b"root:x:0:\nadm:x:4:syslog,usuario\nsudo:x:27:usuario\nvideo:x:44:otro, usuario\nusuario:x:1000:\ninput:x:105:\nroto\nmal:x:no:usuario\n";
        let mut g = [0u32; MAX_GRUPOS];
        let n = grupos_de(texto, b"usuario", 1000, &mut g);
        assert_eq!(&g[..n], &[1000, 4, 27, 44]);
        // Sin grupos extra: solo el suyo.
        assert_eq!(grupos_de(texto, b"nadie", 1001, &mut g), 1);
    }

    #[test]
    fn numeros() {
        assert_eq!(numero(b"1000"), Some(1000));
        assert_eq!(numero(b"4294967295"), Some(u32::MAX));
        assert_eq!(numero(b"4294967296"), None);
        assert_eq!(numero(b""), None);
        assert_eq!(numero(b"10a"), None);
    }
}
