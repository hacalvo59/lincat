//! El ratón y el teclado: se abren todos los dispositivos de `/dev/input` que se dejen abrir.
//!
//! En las pruebas no hay hardware: lo usa solo `arrancar`, que no se compila en ellas.

#![cfg_attr(test, allow(dead_code))]

use input::Input;
use motor::Point2D;

/// Cuántos dispositivos se prueban: de `event0` a `event31`. Los teclados USB, los ratones
/// inalámbricos y los paneles táctiles suelen estar más allá del 7.
pub const MAX_ENTRADAS: usize = 32;

/// Lo que se dice cuando no se pudo abrir ninguno.
pub const AYUDA_PERMISOS: &str = "no se pudo abrir ningún /dev/input/event*.\n  \
    Agregá tu usuario al grupo 'input' (sudo usermod -aG input $USER) y volvé a \
    iniciar sesión, o ejecutá con sudo.";

/// Abre todos los dispositivos que se dejen abrir, con el puntero adentro de la pantalla de
/// `ancho` × `alto` y empezando en `puntero`.
pub fn abrir(ancho: u32, alto: u32, puntero: Point2D) -> [Option<Input>; MAX_ENTRADAS] {
    let mut entradas: [Option<Input>; MAX_ENTRADAS] = [const { None }; MAX_ENTRADAS];
    for (n, lugar) in entradas.iter_mut().enumerate() {
        let mut ruta = [0u8; 20];
        let largo = ruta_de(n, &mut ruta);
        let Ok(mut entrada) = Input::open(&ruta[..largo]) else {
            continue;
        };
        entrada.fijar_limites(ancho, alto);
        entrada.fijar_posicion(puntero);
        *lugar = Some(entrada);
    }
    entradas
}

/// ¿Se abrió al menos uno?
pub fn alguna(entradas: &[Option<Input>]) -> bool {
    entradas.iter().any(|e| e.is_some())
}

/// Escribe `/dev/input/eventN` con su cero final en `ruta` y devuelve cuántos bytes ocupa,
/// cero incluido.
fn ruta_de(n: usize, ruta: &mut [u8; 20]) -> usize {
    const BASE: &[u8] = b"/dev/input/event";
    ruta[..BASE.len()].copy_from_slice(BASE);
    let mut i = BASE.len();
    if n >= 10 {
        ruta[i] = b'0' + (n / 10) as u8;
        i += 1;
    }
    ruta[i] = b'0' + (n % 10) as u8;
    i += 1;
    ruta[i] = 0;
    i + 1
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn rutas() {
        let mut r = [0u8; 20];
        let n = ruta_de(3, &mut r);
        assert_eq!(&r[..n], b"/dev/input/event3\0");
        let n = ruta_de(31, &mut r);
        assert_eq!(&r[..n], b"/dev/input/event31\0");
    }
}
