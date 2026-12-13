//! **Los planos de la placa de video:** imágenes que la placa pone encima de la pantalla por su
//! cuenta, sin que nadie copie píxeles. Para lo que más se mueve: se dibuja una vez en su
//! plano y moverlo (o agrandarlo) es decirle a la placa dónde ponerlo; la pantalla de abajo no
//! se toca ni se vuelve a armar.
//!
//! - [`planos`] lista los planos superpuestos de una tarjeta sin tomarla (se puede correr
//!   desde el escritorio).
//! - [`Display::crear_plano`] toma un plano libre de la salida en uso, con su buffer ARGB
//!   (color premultiplicado + opacidad, como las capas del compositor); se maneja por número.
//! - [`Display::mostrar_plano`] lo pone en un rectángulo de la pantalla (si el tamaño es otro,
//!   la placa lo escala); [`Display::ocultar_plano`] lo saca; [`Display::soltar_plano`] lo
//!   devuelve. Al cerrar la pantalla se sueltan todos.
//! - Girar no: los planos solo se mueven y se escalan. Lo girado va por el compositor.

use super::{drm, iowr, sys, DisplayError, Display, Dumb, CardRes, GETRESOURCES, MAX_IDS, R};
use kernel as k;
use rustgraph_render::Surface;

#[repr(C)]
struct GetPlaneRes {
    plane_id_ptr: u64,
    count_planes: u32,
    _relleno: u32,
}

#[repr(C)]
struct GetPlane {
    plane_id: u32,
    crtc_id: u32,
    fb_id: u32,
    possible_crtcs: u32,
    gamma_size: u32,
    count_format_types: u32,
    format_type_ptr: u64,
}

#[repr(C)]
struct SetPlane {
    plane_id: u32,
    crtc_id: u32,
    fb_id: u32,
    flags: u32,
    crtc_x: i32,
    crtc_y: i32,
    crtc_w: u32,
    crtc_h: u32,
    // Origen en el buffer, en 16.16 (el orden es el del kernel: x, y, alto, ancho).
    src_x: u32,
    src_y: u32,
    src_h: u32,
    src_w: u32,
}

const _: () = assert!(core::mem::size_of::<GetPlaneRes>() == 16);
const _: () = assert!(core::mem::size_of::<GetPlane>() == 32);
const _: () = assert!(core::mem::size_of::<SetPlane>() == 48);

const GETPLANERESOURCES: usize = iowr(0xB5, core::mem::size_of::<GetPlaneRes>());
const GETPLANE: usize = iowr(0xB6, core::mem::size_of::<GetPlane>());
const SETPLANE: usize = iowr(0xB7, core::mem::size_of::<SetPlane>());

/// ARGB8888 y XRGB8888 (los códigos de formato de DRM).
pub const FORMATO_ARGB: u32 = u32::from_le_bytes(*b"AR24");
pub const FORMATO_XRGB: u32 = u32::from_le_bytes(*b"XR24");

/// Tope de planos que se listan y de planos tomados a la vez.
pub const MAX_PLANOS: usize = 16;
pub const MAX_TOMADOS: usize = 4;
const MAX_FORMATOS: usize = 64;

/// Un plano superpuesto de la tarjeta.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct InfoPlano {
    pub id: u32,
    /// Bit i = puede ir sobre el CRTC número i.
    pub posibles: u32,
    /// Lo está usando alguien (tiene CRTC o imagen).
    pub en_uso: bool,
    /// Acepta ARGB8888 (con opacidad).
    pub argb: bool,
    pub formatos: u32,
}

/// Recorre los planos superpuestos de la tarjeta abierta en `fd`. Devuelve cuántos hay.
fn recorrer(fd: i32, mut f: impl FnMut(InfoPlano)) -> R<usize> {
    let mut res = GetPlaneRes { plane_id_ptr: 0, count_planes: 0, _relleno: 0 };
    drm(fd, GETPLANERESOURCES, &mut res, "GETPLANERESOURCES")?;
    let n = res.count_planes as usize;
    if n > MAX_PLANOS {
        return Err(DisplayError::DemasiadosRecursos);
    }
    let mut ids = [0u32; MAX_PLANOS];
    res.plane_id_ptr = ids.as_mut_ptr() as u64;
    drm(fd, GETPLANERESOURCES, &mut res, "GETPLANERESOURCES")?;
    let n = (res.count_planes as usize).min(n);
    for &id in &ids[..n] {
        let mut formatos = [0u32; MAX_FORMATOS];
        let mut p = GetPlane { plane_id: id, crtc_id: 0, fb_id: 0, possible_crtcs: 0, gamma_size: 0, count_format_types: 0, format_type_ptr: 0 };
        drm(fd, GETPLANE, &mut p, "GETPLANE")?;
        let nf = (p.count_format_types as usize).min(MAX_FORMATOS);
        p.count_format_types = nf as u32;
        p.format_type_ptr = formatos.as_mut_ptr() as u64;
        drm(fd, GETPLANE, &mut p, "GETPLANE")?;
        f(InfoPlano {
            id,
            posibles: p.possible_crtcs,
            en_uso: p.crtc_id != 0 || p.fb_id != 0,
            argb: formatos[..nf].contains(&FORMATO_ARGB),
            formatos: nf as u32,
        });
    }
    Ok(n)
}

/// Lista los planos superpuestos de la tarjeta `ruta` (terminada en cero) sin tomarla.
pub fn planos(ruta: &[u8], f: impl FnMut(InfoPlano)) -> R<usize> {
    let fd = sys(k::open(ruta, k::O_RDWR | k::O_CLOEXEC), "open(tarjeta)")?;
    let r = recorrer(fd, f);
    let _ = k::close(fd);
    r
}

/// Un plano tomado: cuál es y su buffer.
#[derive(Copy, Clone)]
pub(crate) struct Tomado {
    id: u32,
    buf: Dumb,
    ancho: u32,
    alto: u32,
    /// El buffer anterior, que se libera recién cuando el nuevo ya se ve (liberar un buffer en
    /// pantalla apaga el plano).
    viejo: Option<Dumb>,
}

/// Deja todo el buffer transparente (opacidad 0): `clear` no toca el byte de arriba.
fn limpiar_opacidad(s: &mut Surface) {
    let (w, h, stride) = (s.width() as usize, s.height() as usize, s.stride_px() as usize);
    let p = s.puntero();
    for y in 0..h {
        // SAFETY: la fila y está dentro del buffer del plano.
        unsafe { core::slice::from_raw_parts_mut(p.add(y * stride), w) }.fill(0);
    }
}

/// El índice del CRTC `crtc` entre los de la tarjeta (para el bit de `posibles`).
pub(crate) fn indice_crtc(fd: i32, crtc: u32) -> R<u32> {
    let mut res: CardRes = unsafe { core::mem::zeroed() };
    drm(fd, GETRESOURCES, &mut res, "GETRESOURCES")?;
    let n = res.count_crtcs as usize;
    if n > MAX_IDS {
        return Err(DisplayError::DemasiadosRecursos);
    }
    let mut ids = [0u32; MAX_IDS];
    res.crtc_id_ptr = ids.as_mut_ptr() as u64;
    res.count_connectors = 0;
    res.count_fbs = 0;
    res.count_encoders = 0;
    drm(fd, GETRESOURCES, &mut res, "GETRESOURCES")?;
    ids[..n].iter().position(|&c| c == crtc).map(|i| i as u32).ok_or(DisplayError::SinCrtc)
}

impl Display {
    /// Toma un plano libre de esta salida que acepte opacidad y le crea un buffer de
    /// `ancho` × `alto`. Devuelve su número. `SinPlano` si no queda ninguno.
    pub fn crear_plano(&mut self, ancho: u32, alto: u32) -> R<u8> {
        let hueco = self.planos.iter().position(|p| p.is_none()).ok_or(DisplayError::SinPlano)?;
        let bit = 1u32 << indice_crtc(self.fd, self.crtc_id)?;
        let mut elegido = None;
        let tomados = self.planos;
        recorrer(self.fd, |p| {
            let ya = tomados.iter().flatten().any(|t| t.id == p.id);
            if elegido.is_none() && p.argb && !p.en_uso && !ya && p.posibles & bit != 0 {
                elegido = Some(p.id);
            }
        })?;
        let id = elegido.ok_or(DisplayError::SinPlano)?;
        let buf = Self::crear_buffer_con(self.fd, ancho, alto, 32)?;
        self.planos[hueco] = Some(Tomado { id, buf, ancho, alto, viejo: None });
        Ok(hueco as u8)
    }

    /// Le da al plano `n` un buffer nuevo de `ancho` × `alto` (transparente) sin apagarlo: se
    /// ve en la próxima [`mostrar_plano`](Self::mostrar_plano), y recién ahí se libera el
    /// anterior. Encender y apagar un plano hace que la placa recalcule cuánto lee por cuadro
    /// (puede parpadear); cambiarle la imagen, no.
    pub fn cambiar_tamano_plano(&mut self, n: u8, ancho: u32, alto: u32) -> R<()> {
        let t = self.planos.get(n as usize).copied().flatten().ok_or(DisplayError::SinPlano)?;
        if let Some(v) = t.viejo {
            // Uno que nunca llegó a verse: ya no está en pantalla.
            Self::liberar(self.fd, &v);
        }
        let buf = Self::crear_buffer_con(self.fd, ancho, alto, 32)?;
        self.planos[n as usize] = Some(Tomado { id: t.id, buf, ancho, alto, viejo: Some(t.buf) });
        if let Some(mut sp) = self.superficie_plano(n) {
            limpiar_opacidad(&mut sp);
        }
        Ok(())
    }

    /// Tamaño del buffer del plano `n`.
    pub fn tamano_plano(&self, n: u8) -> Option<(u32, u32)> {
        self.planos.get(n as usize).copied().flatten().map(|t| (t.ancho, t.alto))
    }

    /// El buffer del plano `n` para dibujarlo (ARGB premultiplicado: R=16, G=8, B=0 y la
    /// opacidad arriba, como las capas del compositor).
    pub fn superficie_plano(&self, n: u8) -> Option<Surface> {
        let t = self.planos.get(n as usize)?.as_ref()?;
        // SAFETY: el mmap cubre `pitch * alto` bytes y vive mientras el plano esté tomado.
        Some(unsafe { Surface::new(t.buf.map as *mut u32, t.ancho, t.alto, t.buf.pitch / 4, 16, 8, 0) })
    }

    /// Muestra el plano `n` en el rectángulo de pantalla (x, y, ancho, alto); si el tamaño no
    /// es el de su buffer, la placa lo escala. Mover = volver a llamarla.
    pub fn mostrar_plano(&mut self, n: u8, x: i32, y: i32, ancho: u32, alto: u32) -> R<()> {
        let t = self.planos.get(n as usize).copied().flatten().ok_or(DisplayError::SinPlano)?;
        let mut sp = SetPlane {
            plane_id: t.id,
            crtc_id: self.crtc_id,
            fb_id: t.buf.fb_id,
            flags: 0,
            crtc_x: x,
            crtc_y: y,
            crtc_w: ancho,
            crtc_h: alto,
            src_x: 0,
            src_y: 0,
            src_h: t.alto << 16,
            src_w: t.ancho << 16,
        };
        drm(self.fd, SETPLANE, &mut sp, "SETPLANE")?;
        // El buffer nuevo ya se ve: el anterior se puede liberar.
        if let Some(v) = t.viejo {
            Self::liberar(self.fd, &v);
            if let Some(Some(tt)) = self.planos.get_mut(n as usize) {
                tt.viejo = None;
            }
        }
        Ok(())
    }

    /// Saca el plano `n` de la pantalla (sigue tomado).
    pub fn ocultar_plano(&mut self, n: u8) -> R<()> {
        let t = self.planos.get(n as usize).copied().flatten().ok_or(DisplayError::SinPlano)?;
        let mut sp = SetPlane { plane_id: t.id, crtc_id: 0, fb_id: 0, flags: 0, crtc_x: 0, crtc_y: 0, crtc_w: 0, crtc_h: 0, src_x: 0, src_y: 0, src_h: 0, src_w: 0 };
        drm(self.fd, SETPLANE, &mut sp, "SETPLANE")
    }

    /// Saca y devuelve el plano `n` (libera su buffer).
    pub fn soltar_plano(&mut self, n: u8) {
        if self.planos.get(n as usize).copied().flatten().is_some() {
            let _ = self.ocultar_plano(n);
            if let Some(t) = self.planos[n as usize].take() {
                Self::liberar(self.fd, &t.buf);
                if let Some(v) = t.viejo {
                    Self::liberar(self.fd, &v);
                }
            }
        }
    }

    /// Suelta todos los planos (al cerrar).
    pub(crate) fn soltar_planos(&mut self) {
        for n in 0..MAX_TOMADOS as u8 {
            self.soltar_plano(n);
        }
    }
}
