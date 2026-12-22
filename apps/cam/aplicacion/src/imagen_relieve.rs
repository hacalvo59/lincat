//! La imagen en grises de los relieves «imagen»: el PNG del sketch, leído y decodificado en la
//! memoria que da `main` (el archivo, el trabajo del PNG y los píxeles). Queda guardada la
//! última que se leyó: mientras el sketch use la misma ruta no se vuelve a leer.

use kernel::{self as k, Ruta};

/// Píxeles por lado, como mucho (a 0,1 mm por píxel, 204 mm).
pub const MAX_LADO: usize = 2048;
/// Píxeles, como mucho.
pub const PIXELES: usize = MAX_LADO * MAX_LADO;
/// Lo más grande del archivo PNG (bytes).
pub const ARCHIVO_BYTES: usize = 16 << 20;
/// El trabajo del PNG: una imagen RGBA de 8 bits del tamaño más grande (con 16 bits por canal
/// entra la mitad).
pub const TRABAJO_BYTES: usize = MAX_LADO * (1 + 4 * MAX_LADO);

pub struct CacheImagen<'a> {
    archivo: &'a mut [u8],
    trabajo: &'a mut [u8],
    px: &'a mut [u32],
    ruta: [u8; croquis::tallado::LARGO_RUTA_IMAGEN],
    largo: usize,
    ancho: usize,
    alto: usize,
}

impl<'a> CacheImagen<'a> {
    pub fn nueva(archivo: &'a mut [u8], trabajo: &'a mut [u8], px: &'a mut [u32]) -> CacheImagen<'a> {
        CacheImagen { archivo, trabajo, px, ruta: [0; croquis::tallado::LARGO_RUTA_IMAGEN], largo: 0, ancho: 0, alto: 0 }
    }

    /// Olvida la guardada (la próxima vez se lee de nuevo, aunque sea la misma ruta).
    pub fn olvidar(&mut self) {
        self.largo = 0;
    }

    /// La imagen de `ruta` (ancho, alto y píxeles 0xAARRGGBB), leída si no es la guardada.
    pub fn cargar(&mut self, ruta: &str) -> Result<(usize, usize, &[u32]), &'static str> {
        let r = ruta.as_bytes();
        if self.largo == 0 || r != &self.ruta[..self.largo] {
            self.largo = 0;
            self.leer(r)?;
            self.ruta[..r.len()].copy_from_slice(r);
            self.largo = r.len();
        }
        Ok((self.ancho, self.alto, &self.px[..self.ancho * self.alto]))
    }

    fn leer(&mut self, ruta: &[u8]) -> Result<(), &'static str> {
        if ruta.is_empty() || ruta.len() > self.ruta.len() {
            return Err("la ruta de la imagen no vale");
        }
        let r = Ruta::de(ruta).map_err(|_| "la ruta de la imagen es demasiado larga")?;
        let n = k::leer_archivo(r.con_cero(), self.archivo).map_err(|_| "no se pudo leer el archivo de la imagen")?;
        if n == self.archivo.len() {
            return Err("el archivo de la imagen es demasiado grande (hasta 16 MB)");
        }
        let png = &self.archivo[..n];
        let info = rustgraph_imagen::info(png).map_err(|_| "la imagen no es un PNG que se pueda leer")?;
        let (ancho, alto) = (info.ancho as usize, info.alto as usize);
        if ancho > MAX_LADO || alto > MAX_LADO {
            return Err("la imagen es demasiado grande (hasta 2048 × 2048 píxeles)");
        }
        if info.tamano_trabajo() > self.trabajo.len() || info.pixeles() > self.px.len() {
            return Err("la imagen es demasiado grande para la memoria (con 16 bits por color, hasta la mitad)");
        }
        rustgraph_imagen::decodificar(png, self.trabajo, self.px).map_err(|_| "la imagen PNG está dañada o usa algo que no se lee (entrelazada)")?;
        (self.ancho, self.alto) = (ancho, alto);
        Ok(())
    }
}
