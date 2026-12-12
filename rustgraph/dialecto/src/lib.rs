#![no_std]

use motor::{Point2D, Rect};

// ──────────────────────────────────────────────────────────────────────────────
// Transformación
// ──────────────────────────────────────────────────────────────────────────────

/// Transformación entera pura: traslación + escala.
/// Sirve para animar objetos (desplazarlos o agrandarlos) sin floats.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Transform {
    pub dx: i32,
    pub dy: i32,
    pub scale: u32, // 1 = normal, 2 = doble, etc.
}

impl Transform {
    /// Identidad: sin desplazamiento, escala 1.
    pub const fn identidad() -> Self {
        Self {
            dx: 0,
            dy: 0,
            scale: 1,
        }
    }

    /// Solo traslación.
    pub const fn traslacion(dx: i32, dy: i32) -> Self {
        Self { dx, dy, scale: 1 }
    }

    /// Aplica la transformación a un `Rect` y devuelve el rect en pantalla.
    pub const fn aplicar(&self, r: Rect) -> Rect {
        Rect::new(
            r.x.saturating_add(self.dx),
            r.y.saturating_add(self.dy),
            r.w.saturating_mul(self.scale),
            r.h.saturating_mul(self.scale),
        )
    }
}

// ──────────────────────────────────────────────────────────────────────────────
// Características visuales
// ──────────────────────────────────────────────────────────────────────────────

/// Estilo de un objeto: colores y grosor de borde.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Caracteristicas {
    pub color_fondo: [u8; 3], // RGB
    pub color_borde: [u8; 3], // RGB
    pub grosor_borde: u32,
    pub visible: bool,
}

impl Caracteristicas {
    pub const fn por_defecto() -> Self {
        Self {
            color_fondo: [40, 45, 55],
            color_borde: [240, 240, 250],
            grosor_borde: 2,
            visible: true,
        }
    }
}

// ──────────────────────────────────────────────────────────────────────────────
// Objeto con nombre
// ──────────────────────────────────────────────────────────────────────────────

/// Un objeto de la interfaz con nombre, geometría, transformación y estilo.
#[derive(Clone, Debug)]
pub struct Objeto {
    pub nombre: &'static str,
    pub rect: Rect,
    pub transform: Transform,
    pub estilo: Caracteristicas,
}

impl Objeto {
    /// Crea un objeto con transform identidad y estilo por defecto.
    pub const fn nuevo(nombre: &'static str, rect: Rect) -> Self {
        Self {
            nombre,
            rect,
            transform: Transform::identidad(),
            estilo: Caracteristicas::por_defecto(),
        }
    }

    /// Devuelve el `Rect` final en pantalla tras aplicar la transformación.
    pub const fn rect_pantalla(&self) -> Rect {
        self.transform.aplicar(self.rect)
    }

    /// Indica si el punto `p` está dentro del objeto (en coordenadas de pantalla).
    pub const fn contiene(&self, p: Point2D) -> bool {
        self.rect_pantalla().contains(p)
    }
}
