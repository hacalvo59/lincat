//! Configuración (`cam.conf`): texto `clave = valor`, `#` comenta.
//!
//! Tolerante: una clave desconocida o un valor mal escrito no impide arrancar;
//! se usa el valor por defecto y se anota el primer aviso con su línea.

use cam_biblioteca::generador::{Lado, ParametrosCorte, Sentido};
use cam_biblioteca::simulacion::ConfiguracionSimulacion;
use componentes::teclado::Distribucion;
use motor::q64::Q64;

/// Texto UTF-8 de capacidad fija (se corta en un límite de carácter).
#[derive(Copy, Clone, PartialEq, Eq)]
pub struct TextoFijo<const N: usize> {
    b: [u8; N],
    n: usize,
}

impl<const N: usize> TextoFijo<N> {
    pub const fn vacio() -> Self {
        Self { b: [0; N], n: 0 }
    }

    pub fn de(t: &str) -> Self {
        let mut n = t.len().min(N);
        while !t.is_char_boundary(n) {
            n -= 1;
        }
        let mut s = Self::vacio();
        s.b[..n].copy_from_slice(&t.as_bytes()[..n]);
        s.n = n;
        s
    }

    pub fn como_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }

    pub fn como_bytes(&self) -> &[u8] {
        &self.b[..self.n]
    }

    pub const fn esta_vacio(&self) -> bool {
        self.n == 0
    }

    /// Agrega al final (lo que no entra se corta).
    pub fn agregar(&mut self, t: &str) {
        let libre = N - self.n;
        let mut k = t.len().min(libre);
        while !t.is_char_boundary(k) {
            k -= 1;
        }
        self.b[self.n..self.n + k].copy_from_slice(&t.as_bytes()[..k]);
        self.n += k;
    }
}

impl<const N: usize> core::fmt::Write for TextoFijo<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.agregar(s);
        Ok(())
    }
}

impl<const N: usize> core::fmt::Debug for TextoFijo<N> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{:?}", self.como_str())
    }
}

/// Aviso de configuración: línea y clave.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct AvisoConfig {
    pub linea: u32,
    pub clave: TextoFijo<48>,
}

#[derive(Copy, Clone, Debug)]
pub struct Config {
    pub empresa_nombre: TextoFijo<80>,
    pub empresa_direccion: TextoFijo<120>,
    pub empresa_telefono: TextoFijo<60>,
    pub empresa_email: TextoFijo<80>,
    pub empresa_logo: TextoFijo<256>,
    pub segundos_inicio: u32,
    pub teclado: Distribucion,
    pub tema_claro: bool,
    /// Dispositivo DRM (clave `pantalla`); vacío = probar /dev/dri/card0…3.
    pub pantalla: TextoFijo<64>,
    /// La salida de video preferida: hdmi, dp, interna (vacío: la primera conectada).
    pub salida: TextoFijo<16>,
    pub carpeta: TextoFijo<256>,
    pub usb: TextoFijo<256>,
    /// Archivo de la biblioteca de herramientas (clave `herramientas`; si no
    /// está, `main` usa `herramientas.conf` junto a cam.conf).
    pub ruta_herramientas: TextoFijo<256>,
    /// Archivo de las máquinas del taller (clave `maquinas`; si no está, `main` usa
    /// `maquinas.conf` junto a cam.conf; sin archivo, las de fábrica).
    pub ruta_maquinas: TextoFijo<256>,
    /// Dónde se guarda el lugar de los paneles. No se lee de cam.conf: `main`
    /// pone `paneles.conf` junto a él (vacío = no se guarda).
    pub ruta_paneles: TextoFijo<256>,
    /// Carpeta personal ($HOME). No se lee de cam.conf: la pone `main`.
    pub inicio: TextoFijo<256>,
    pub red_ip: Option<[u8; 4]>,
    pub red_puerto: u16,
    pub corte: ParametrosCorte,
    pub simulacion: ConfiguracionSimulacion,
    /// Primer aviso (clave desconocida o valor inválido).
    pub aviso: Option<AvisoConfig>,
}

impl Config {
    /// Cambia `~` al principio de las carpetas (`carpeta`, `usb`, `herramientas`) por la
    /// carpeta personal (`inicio`). Así `cam.conf` sirve igual en cualquier usuario. Si no
    /// entra (más de 256 bytes), queda como estaba.
    pub fn expandir_inicio(&mut self) {
        let inicio = self.inicio;
        if inicio.esta_vacio() {
            return;
        }
        for t in [&mut self.carpeta, &mut self.usb, &mut self.ruta_herramientas, &mut self.ruta_maquinas] {
            let b = t.como_bytes();
            if b != b"~" && !b.starts_with(b"~/") {
                continue;
            }
            let (i, r) = (inicio.como_bytes(), &b[1..]);
            if i.len() + r.len() > 256 {
                continue;
            }
            let mut buf = [0u8; 256];
            buf[..i.len()].copy_from_slice(i);
            buf[i.len()..i.len() + r.len()].copy_from_slice(r);
            if let Ok(s) = core::str::from_utf8(&buf[..i.len() + r.len()]) {
                *t = TextoFijo::de(s);
            }
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            empresa_nombre: TextoFijo::de("Mi empresa"),
            empresa_direccion: TextoFijo::vacio(),
            empresa_telefono: TextoFijo::vacio(),
            empresa_email: TextoFijo::vacio(),
            empresa_logo: TextoFijo::vacio(),
            segundos_inicio: 3,
            teclado: Distribucion::Latinoamerica,
            tema_claro: false,
            pantalla: TextoFijo::vacio(),
            salida: TextoFijo::vacio(),
            carpeta: TextoFijo::de("/"),
            usb: TextoFijo::de("/media"),
            inicio: TextoFijo::vacio(),
            ruta_herramientas: TextoFijo::vacio(),
            ruta_maquinas: TextoFijo::vacio(),
            ruta_paneles: TextoFijo::vacio(),
            red_ip: None,
            red_puerto: 23,
            corte: ParametrosCorte::default(),
            simulacion: ConfiguracionSimulacion::default(),
            aviso: None,
        }
    }
}

fn numero(v: &str) -> Option<Q64> {
    Q64::leer(v.as_bytes())
}

fn entero(v: &str) -> Option<u32> {
    v.parse::<u32>().ok()
}

/// Lee la configuración. Lo que falta queda con su valor por defecto.
pub fn leer(texto: &[u8]) -> Config {
    let mut c = Config::default();
    let texto = core::str::from_utf8(texto).unwrap_or("");
    for (i, linea) in texto.lines().enumerate() {
        let linea = linea.trim();
        if linea.is_empty() || linea.starts_with('#') {
            continue;
        }
        let Some((clave, valor)) = linea.split_once('=') else {
            c.aviso = c.aviso.or(Some(AvisoConfig { linea: i as u32 + 1, clave: TextoFijo::de(linea) }));
            continue;
        };
        let (clave, valor) = (clave.trim(), valor.trim());
        let ok = aplicar(&mut c, clave, valor);
        if !ok && c.aviso.is_none() {
            c.aviso = Some(AvisoConfig { linea: i as u32 + 1, clave: TextoFijo::de(clave) });
        }
    }
    c
}

fn aplicar(c: &mut Config, clave: &str, v: &str) -> bool {
    let q = |destino: &mut Q64| numero(v).filter(|x| *x >= Q64::CERO).map(|x| *destino = x).is_some();
    match clave {
        "empresa.nombre" => c.empresa_nombre = TextoFijo::de(v),
        "empresa.direccion" => c.empresa_direccion = TextoFijo::de(v),
        "empresa.telefono" => c.empresa_telefono = TextoFijo::de(v),
        "empresa.email" => c.empresa_email = TextoFijo::de(v),
        "empresa.logo" => c.empresa_logo = TextoFijo::de(v),
        "inicio.segundos" => return entero(v).map(|s| c.segundos_inicio = s.min(60)).is_some(),
        "teclado" => {
            c.teclado = match v {
                "us" => Distribucion::Us,
                "latinoamerica" => Distribucion::Latinoamerica,
                "espana" | "españa" => Distribucion::Espana,
                _ => return false,
            }
        }
        "tema" => {
            c.tema_claro = match v {
                "claro" => true,
                "oscuro" => false,
                _ => return false,
            }
        }
        "pantalla" => c.pantalla = TextoFijo::de(v),
        "salida" => c.salida = TextoFijo::de(v),
        "carpeta" => c.carpeta = TextoFijo::de(v),
        "usb" => c.usb = TextoFijo::de(v),
        "herramientas" => c.ruta_herramientas = TextoFijo::de(v),
        "maquinas" => c.ruta_maquinas = TextoFijo::de(v),
        "red.ip" => return kernel::leer_ipv4(v.as_bytes()).map(|ip| c.red_ip = Some(ip)).is_some(),
        "red.puerto" => return entero(v).filter(|p| (1..=65535).contains(p)).map(|p| c.red_puerto = p as u16).is_some(),
        "corte.diametro" => return q(&mut c.corte.diametro),
        "corte.profundidad" => return q(&mut c.corte.profundidad),
        "corte.paso_z" => return q(&mut c.corte.paso_z),
        "corte.z_seguro" => return numero(v).map(|x| c.corte.z_seguro = x).is_some(),
        "corte.avance" => return q(&mut c.corte.avance),
        "corte.avance_z" => return q(&mut c.corte.avance_z),
        "corte.rpm" => return entero(v).map(|r| c.corte.rpm = r).is_some(),
        "corte.decimales" => return entero(v).filter(|d| *d <= 6).map(|d| c.corte.decimales = d).is_some(),
        "corte.lado" => {
            c.corte.lado = match v {
                "exterior" => Lado::Exterior,
                "interior" => Lado::Interior,
                "centro" => Lado::Centro,
                _ => return false,
            }
        }
        "corte.sentido" => {
            c.corte.sentido = match v {
                "concordante" => Sentido::Concordante,
                "convencional" => Sentido::Convencional,
                _ => return false,
            }
        }
        "simulacion.avance_rapido" => return q(&mut c.simulacion.avance_rapido),
        "simulacion.avance_por_defecto" => return q(&mut c.simulacion.avance_por_defecto),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {

    #[test]
    fn la_tilde_es_la_carpeta_personal() {
        let mut c = Config::default();
        c.inicio = TextoFijo::de("/home/alguien");
        c.carpeta = TextoFijo::de("~/programas");
        c.usb = TextoFijo::de("/media");
        c.ruta_herramientas = TextoFijo::de("~");
        c.expandir_inicio();
        assert_eq!(c.carpeta.como_bytes(), b"/home/alguien/programas");
        assert_eq!(c.usb.como_bytes(), b"/media", "sin tilde no cambia");
        assert_eq!(c.ruta_herramientas.como_bytes(), b"/home/alguien");
    }
    use super::*;

    #[test]
    fn lee_el_ejemplo_del_repositorio() {
        let c = leer(include_bytes!("../cam.conf"));
        assert_eq!(c.aviso, None, "el cam.conf de ejemplo no debe tener avisos");
        assert_eq!(c.empresa_nombre.como_str(), "Taller de Mecanizado Ejemplo");
        assert_eq!(c.red_ip, Some([192, 168, 0, 50]));
        assert_eq!(c.red_puerto, 23);
        assert_eq!(c.teclado, Distribucion::Latinoamerica);
        assert_eq!(c.corte.diametro, Q64::de_entero(6));
        assert_eq!(c.corte.lado, Lado::Exterior);
        assert_eq!(c.simulacion.avance_rapido, Q64::de_entero(5000));
        assert!(c.pantalla.esta_vacio(), "por defecto se busca la pantalla sola");
    }

    #[test]
    fn pantalla_explicita() {
        let c = leer(b"pantalla = /dev/dri/card0\n");
        assert_eq!(c.aviso, None);
        assert_eq!(c.pantalla.como_str(), "/dev/dri/card0");
    }

    #[test]
    fn avisa_y_sigue() {
        let c = leer("# hola\nempresa.nombre = Año Ñandú SRL\ncorte.diametro = abc\nred.ip = 999.1.1.1\nsin_igual\n".as_bytes());
        assert_eq!(c.empresa_nombre.como_str(), "Año Ñandú SRL");
        assert_eq!(c.corte.diametro, Q64::de_entero(6), "valor inválido: queda el de fábrica");
        assert_eq!(c.aviso.unwrap().linea, 3);
        assert_eq!(c.aviso.unwrap().clave.como_str(), "corte.diametro");
        assert_eq!(c.red_ip, None);
    }

    #[test]
    fn texto_fijo_corta_bien() {
        let t: TextoFijo<5> = TextoFijo::de("añoñu");
        assert_eq!(t.como_str(), "año");
        let mut u: TextoFijo<8> = TextoFijo::de("ab");
        core::fmt::Write::write_fmt(&mut u, format_args!("{}-{}", 12, "ñññ")).unwrap();
        assert_eq!(u.como_str(), "ab12-ñ");
    }
}
