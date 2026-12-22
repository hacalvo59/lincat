//! La imagen en grises de los relieves «imagen»: el PNG del sketch, leído y decodificado en la
//! memoria que da `main` (el archivo, el trabajo del PNG y los píxeles). Queda guardada la
//! última que se leyó: mientras el sketch use la misma ruta no se vuelve a leer.
//!
//! También saca los contornos de una imagen para dibujarlos en el sketch
//! ([`CacheImagen::plan_contornos`] y [`CacheImagen::recorrer`]), con las marcas y la vuelta
//! que da `main`.

use kernel::{self as k, Ruta};
use motor::q64::{Punto2, Q64};
use relieve::imagen::Imagen;
use relieve::vectorizar::{self, Opciones};

/// Píxeles por lado, como mucho (a 0,1 mm por píxel, 204 mm).
pub const MAX_LADO: usize = 2048;
/// Píxeles, como mucho.
pub const PIXELES: usize = MAX_LADO * MAX_LADO;
/// Lo más grande del archivo PNG (bytes).
pub const ARCHIVO_BYTES: usize = 16 << 20;
/// El trabajo del PNG: una imagen RGBA de 8 bits del tamaño más grande (con 16 bits por canal
/// entra la mitad).
pub const TRABAJO_BYTES: usize = MAX_LADO * (1 + 4 * MAX_LADO);
/// Las marcas para sacar los contornos de la imagen más grande.
pub const MARCAS: usize = vectorizar::largo_marcas(MAX_LADO, MAX_LADO);
/// Los puntos de una vuelta ya simplificada, como mucho.
pub const VUELTA: usize = 4096;
/// Los tramos de una vuelta, como mucho (lo que entra en un contorno del sketch).
pub const MAX_TRAMOS: usize = croquis::extrusion::MAX_CONTORNO - 16;
/// Las veces que se duplica la tolerancia buscando que los contornos entren en el sketch.
const INTENTOS: usize = 12;

/// Cómo se sacan los contornos de una imagen (sale de [`CacheImagen::plan_contornos`]).
#[derive(Copy, Clone, Debug)]
pub struct PlanContornos {
    pub caja: (Punto2, Punto2),
    /// Lo que se dibuja es lo oscuro (la imagen va invertida): un dibujo sobre papel claro.
    pub oscuro: bool,
    pub opciones: Opciones,
    pub vueltas: usize,
    pub lineas: usize,
    pub ancho: usize,
    pub alto: usize,
}

pub struct CacheImagen<'a> {
    archivo: &'a mut [u8],
    trabajo: &'a mut [u8],
    px: &'a mut [u32],
    marcas: &'a mut [u8],
    vuelta: &'a mut [Punto2],
    ruta: [u8; croquis::tallado::LARGO_RUTA_IMAGEN],
    largo: usize,
    ancho: usize,
    alto: usize,
}

impl<'a> CacheImagen<'a> {
    pub fn nueva(archivo: &'a mut [u8], trabajo: &'a mut [u8], px: &'a mut [u32], marcas: &'a mut [u8], vuelta: &'a mut [Punto2]) -> CacheImagen<'a> {
        CacheImagen { archivo, trabajo, px, marcas, vuelta, ruta: [0; croquis::tallado::LARGO_RUTA_IMAGEN], largo: 0, ancho: 0, alto: 0 }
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

    /// Lee la imagen de `ruta` (de nuevo, aunque sea la guardada) y prepara cómo sacar sus
    /// contornos adentro de `caja`: lo que se dibuja es lo que menos hay (lo oscuro sobre papel
    /// claro), los detalles de menos de 4 píxeles se descartan y la tolerancia arranca en medio
    /// píxel y se duplica hasta que todo entra en `lugar` líneas (y cada vuelta en un contorno).
    pub fn plan_contornos(&mut self, ruta: &str, caja: (Punto2, Punto2), lugar: usize) -> Result<PlanContornos, &'static str> {
        self.olvidar();
        let (ancho, alto) = {
            let (w, h, _) = self.cargar(ruta)?;
            (w, h)
        };
        let px = &self.px[..ancho * alto];
        let base = Imagen::ajustada(ancho, alto, px, caja.0, caja.1, false).map_err(|_| "la imagen no entra en el contorno elegido")?;
        let suma: u64 = (0..alto).flat_map(|y| (0..ancho).map(move |x| (x, y))).map(|(x, y)| base.gris(x, y) as u64).sum();
        let oscuro = suma > 127 * (ancho * alto) as u64;
        let img = Imagen { invertir: oscuro, ..base };
        let cuatro = img.lado.mul(Q64::de_entero(4));
        let mut opciones = Opciones { umbral: 127, tolerancia: img.lado.div_entero(2).max(Q64::de_fraccion(1, 50)), area_min: cuatro.mul(cuatro), max_tramos: MAX_TRAMOS };
        for _ in 0..INTENTOS {
            let (mut vueltas, mut lineas) = (0usize, 0usize);
            match vectorizar::contornos(&img, &opciones, self.marcas, self.vuelta, |v| {
                vueltas += 1;
                lineas += v.len();
            }) {
                Ok(_) if lineas <= lugar => {
                    if vueltas == 0 {
                        return Err("la imagen no tiene contornos que dibujar (es toda pareja)");
                    }
                    return Ok(PlanContornos { caja, oscuro, opciones, vueltas, lineas, ancho, alto });
                }
                // Muchas líneas, o una vuelta que no entra: con más tolerancia.
                Ok(_) | Err(relieve::ErrorRelieve::Contorno) => {}
                Err(_) => return Err("no alcanza la memoria para sacar los contornos"),
            }
            opciones.tolerancia = opciones.tolerancia + opciones.tolerancia;
        }
        Err("la imagen tiene demasiado detalle para el sketch (hasta 2048 líneas)")
    }

    /// Recorre los contornos del plan (con la imagen guardada): `vuelta(puntos)` por cada uno;
    /// si devuelve `false`, para. `false` si no se pudo.
    pub fn recorrer(&mut self, plan: &PlanContornos, mut vuelta: impl FnMut(&[Punto2]) -> bool) -> bool {
        if self.largo == 0 || (self.ancho, self.alto) != (plan.ancho, plan.alto) {
            return false;
        }
        let px = &self.px[..self.ancho * self.alto];
        let Ok(base) = Imagen::ajustada(self.ancho, self.alto, px, plan.caja.0, plan.caja.1, plan.oscuro) else { return false };
        let mut bien = true;
        let r = vectorizar::contornos(&base, &plan.opciones, self.marcas, self.vuelta, |v| bien = bien && vuelta(v));
        r.is_ok() && bien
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
