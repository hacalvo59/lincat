//! Las máquinas del taller y su archivo de texto, `maquinas.conf` (el formato está en
//! [`crate::maquina`]). Hasta [`MAX_MAQUINAS`]; la primera es la de fábrica si no se elige otra.
//!
//! De fábrica (sin archivo): una fresadora y un router de tres ejes, sin puestos: lo mismo que el
//! CAM tenía antes de que hubiera fichas de máquina.
//!
//! Al leer, cada error dice su línea; una clave desconocida es error (no se ignora). Al terminar
//! cada máquina se valida entera ([`Maquina::validar`]).

use crate::biblioteca::{leer_decimal, Linea};
use crate::maquina::{
    CambioHerramienta, Clase, EjeConfigurado, EjeMaquina, ErrorMaquina, GrupoCabezales, Maquina, ModoGrupo, MontajeRotativo, Orientacion, PuestoHerramienta, Sentido,
    TipoCinematica, ZonaSeguridad, MAX_MAQUINAS,
};
use core::fmt;
use fijos::lista::ListaFija;
use fijos::nombre::Nombre;
use motor::q64::{Caja3, Punto3, Q64};

/// Qué está mal en una línea de `maquinas.conf`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoErrorMaquinas {
    /// Ni «clave = valor» ni «[nombre]».
    Sintaxis,
    ClaveDesconocida,
    ValorInvalido,
    /// Datos antes del primer «[nombre]».
    FueraDeMaquina,
    /// Más de [`MAX_MAQUINAS`] máquinas, o más ejes, puestos, grupos o zonas de los que entran.
    Llena,
    NombreRepetido,
    /// La máquina leída no es válida.
    Maquina(ErrorMaquina),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorMaquinas {
    pub linea: u32,
    pub tipo: TipoErrorMaquinas,
}

impl fmt::Display for ErrorMaquinas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "línea {}: ", self.linea)?;
        match self.tipo {
            TipoErrorMaquinas::Sintaxis => write!(f, "se esperaba \"clave = valor\" o \"[nombre de la máquina]\""),
            TipoErrorMaquinas::ClaveDesconocida => write!(f, "clave desconocida"),
            TipoErrorMaquinas::ValorInvalido => write!(f, "valor inválido"),
            TipoErrorMaquinas::FueraDeMaquina => write!(f, "falta \"[nombre de la máquina]\" antes de los datos"),
            TipoErrorMaquinas::Llena => write!(f, "no entra: más de {MAX_MAQUINAS} máquinas, o más ejes, puestos, grupos o zonas de los que admite una"),
            TipoErrorMaquinas::NombreRepetido => write!(f, "ese nombre de máquina ya está"),
            TipoErrorMaquinas::Maquina(e) => write!(f, "{e}"),
        }
    }
}

/// Las máquinas del taller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Maquinas {
    lista: [Maquina; MAX_MAQUINAS],
    n: usize,
}

impl Default for Maquinas {
    fn default() -> Self {
        Self::de_fabrica()
    }
}

impl Maquinas {
    pub fn vacia() -> Self {
        Self { lista: core::array::from_fn(|_| Maquina::default()), n: 0 }
    }

    /// Una fresadora y un router de tres ejes, sin puestos, y un centro de mecanizado (la
    /// fresadora con el cambio automático y un almacén de 24 lugares).
    pub fn de_fabrica() -> Self {
        let mut m = Self::vacia();
        let _ = m.agregar(Maquina::tres_ejes("Fresadora", Clase::Fresadora, CambioHerramienta::Manual));
        let _ = m.agregar(Maquina::tres_ejes("Router", Clase::Router, CambioHerramienta::Manual));
        let mut centro = Maquina::tres_ejes("Centro de mecanizado", Clase::Fresadora, CambioHerramienta::Automatico);
        centro.almacen = 24;
        let _ = m.agregar(centro);
        m
    }

    pub const fn len(&self) -> usize {
        self.n
    }

    pub const fn esta_vacia(&self) -> bool {
        self.n == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = &Maquina> + '_ {
        self.lista[..self.n].iter()
    }

    pub fn get(&self, i: usize) -> Option<&Maquina> {
        self.lista[..self.n].get(i)
    }

    /// La máquina de ese nombre (sin distinguir mayúsculas).
    pub fn buscar(&self, nombre: &str) -> Option<&Maquina> {
        self.iter().find(|m| m.nombre.como_str().eq_ignore_ascii_case(nombre.trim()))
    }

    /// Agrega una máquina válida, con nombre nuevo.
    pub fn agregar(&mut self, m: Maquina) -> Result<(), TipoErrorMaquinas> {
        m.validar().map_err(TipoErrorMaquinas::Maquina)?;
        if self.buscar(m.nombre.como_str()).is_some() {
            return Err(TipoErrorMaquinas::NombreRepetido);
        }
        if self.n == MAX_MAQUINAS {
            return Err(TipoErrorMaquinas::Llena);
        }
        self.lista[self.n] = m;
        self.n += 1;
        Ok(())
    }

    /// Lee `maquinas.conf`.
    pub fn leer(texto: &[u8]) -> Result<Maquinas, ErrorMaquinas> {
        let mut todas = Maquinas::vacia();
        let texto = core::str::from_utf8(texto).map_err(|_| ErrorMaquinas { linea: 1, tipo: TipoErrorMaquinas::Sintaxis })?;
        // La máquina en armado, la línea de su encabezado y si se dijeron sus ejes (los primeros
        // reemplazan a los de fábrica).
        let mut actual: Option<(Maquina, u32, bool)> = None;
        let cerrar = |todas: &mut Maquinas, actual: &mut Option<(Maquina, u32, bool)>| -> Result<(), ErrorMaquinas> {
            if let Some((m, linea, _)) = actual.take() {
                todas.agregar(m).map_err(|tipo| ErrorMaquinas { linea, tipo })?;
            }
            Ok(())
        };
        for (i, linea) in texto.lines().enumerate() {
            let n = i as u32 + 1;
            let error = |tipo| ErrorMaquinas { linea: n, tipo };
            let linea = linea.split('#').next().unwrap_or("").trim();
            if linea.is_empty() {
                continue;
            }
            if let Some(nombre) = linea.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
                cerrar(&mut todas, &mut actual)?;
                let nombre = nombre.trim();
                if nombre.is_empty() || nombre.len() > 32 {
                    return Err(error(TipoErrorMaquinas::ValorInvalido));
                }
                actual = Some((Maquina::tres_ejes(nombre, Clase::Router, CambioHerramienta::Manual), n, false));
                continue;
            }
            let Some((clave, valor)) = linea.split_once('=') else { return Err(error(TipoErrorMaquinas::Sintaxis)) };
            let Some((m, _, con_ejes)) = actual.as_mut() else { return Err(error(TipoErrorMaquinas::FueraDeMaquina)) };
            aplicar(m, con_ejes, clave.trim(), valor.trim()).map_err(error)?;
        }
        cerrar(&mut todas, &mut actual)?;
        Ok(todas)
    }

    /// Escribe `maquinas.conf` (renglón por renglón a `salida`). Lo escrito se vuelve a leer igual.
    pub fn escribir(&self, mut salida: impl FnMut(&[u8])) {
        let mut l = Linea::new();
        let mut emitir = |l: &mut Linea| {
            l.push("\n");
            salida(l.bytes());
            l.n = 0;
        };
        l.push("# Las máquinas del taller.");
        emitir(&mut l);
        for m in self.iter() {
            emitir(&mut l);
            l.push("[");
            l.push(m.nombre.como_str());
            l.push("]");
            emitir(&mut l);
            l.par("clase", m.clase.nombre());
            emitir(&mut l);
            l.par("cinematica", match m.ejes.cinematica {
                TipoCinematica::TresEjes => "tres_ejes",
                TipoCinematica::CabezalAB => "cabezal_ab",
                TipoCinematica::MesaAB => "mesa_ab",
                TipoCinematica::Mixta => "mixta",
            });
            emitir(&mut l);
            l.par("cambio", match m.cambio {
                CambioHerramienta::Ninguno => "ninguno",
                CambioHerramienta::Manual => "manual",
                CambioHerramienta::Automatico => "automatico",
                CambioHerramienta::CabezalFijo => "cabezal_fijo",
            });
            emitir(&mut l);
            if m.almacen > 0 {
                l.push("almacen = ");
                l.num(m.almacen);
                emitir(&mut l);
            }
            for e in m.ejes.ejes.iter() {
                l.push("eje = ");
                l.letra(e.eje.letra());
                if let Some(giro) = e.eje_rotacion {
                    l.push(" ");
                    l.letra(giro.letra());
                }
                if let Some(r) = e.rango {
                    l.push(" ");
                    l.q(r.minimo);
                    l.push(" ");
                    l.q(r.maximo);
                }
                match e.montaje {
                    Some(MontajeRotativo::Cabezal) => l.push(" cabezal"),
                    Some(MontajeRotativo::Mesa) => l.push(" mesa"),
                    None => {}
                }
                if e.continua {
                    l.push(" continuo");
                }
                emitir(&mut l);
            }
            for p in m.puestos.iter() {
                l.push("puesto = ");
                l.num(p.numero_t);
                l.push(" ");
                match p.orientacion {
                    Orientacion::Vertical => l.push("vertical"),
                    Orientacion::Horizontal(s) => l.push(texto_sentido(s)),
                    Orientacion::Sierra { angulo } => {
                        l.push("sierra ");
                        l.q(angulo);
                    }
                }
                for v in [p.desplazamiento.x, p.desplazamiento.y, p.desplazamiento.z] {
                    l.push(" ");
                    l.q(v);
                }
                emitir(&mut l);
            }
            for g in m.grupos.iter() {
                l.push("grupo = ");
                l.push(g.nombre.como_str());
                l.push(if g.modo == ModoGrupo::Simultaneo { " simultaneo" } else { " individual" });
                for t in g.puestos.iter() {
                    l.push(" ");
                    l.num(*t);
                }
                emitir(&mut l);
            }
            for z in m.zonas_seguridad.iter() {
                l.push("zona = ");
                l.push(z.nombre.como_str());
                let (a, b) = (z.limites.min, z.limites.max);
                for v in [a.x, a.y, a.z, b.x, b.y, b.z] {
                    l.push(" ");
                    l.q(v);
                }
                emitir(&mut l);
            }
        }
    }
}

fn texto_sentido(s: Sentido) -> &'static str {
    match s {
        Sentido::MasX => "+x",
        Sentido::MenosX => "-x",
        Sentido::MasY => "+y",
        Sentido::MenosY => "-y",
    }
}

fn leer_eje(t: &str) -> Option<EjeMaquina> {
    Some(match t {
        "X" | "x" => EjeMaquina::X,
        "Y" | "y" => EjeMaquina::Y,
        "Z" | "z" => EjeMaquina::Z,
        "A" | "a" => EjeMaquina::A,
        "B" | "b" => EjeMaquina::B,
        "C" | "c" => EjeMaquina::C,
        "U" | "u" => EjeMaquina::U,
        "V" | "v" => EjeMaquina::V,
        "W" | "w" => EjeMaquina::W,
        _ => return None,
    })
}

/// Un nombre corto (sin espacios: grupos y zonas).
fn nombre(t: &str) -> Option<Nombre> {
    (!t.is_empty() && t.len() <= 32).then(|| Nombre::nuevo(t))
}

fn aplicar(m: &mut Maquina, con_ejes: &mut bool, clave: &str, v: &str) -> Result<(), TipoErrorMaquinas> {
    let inval = TipoErrorMaquinas::ValorInvalido;
    let llena = TipoErrorMaquinas::Llena;
    let q = |t: &str| leer_decimal(t).ok_or(inval);
    match clave {
        "clase" => {
            m.clase = match v {
                "fresadora" => Clase::Fresadora,
                "router" | "pantografo" | "pantógrafo" => Clase::Router,
                "torno" => Clase::Torno,
                _ => return Err(inval),
            };
            if m.clase == Clase::Torno && !*con_ejes {
                m.ejes = crate::maquina::ConfiguracionEjes::torno();
            }
        }
        "cinematica" => {
            m.ejes.cinematica = match v {
                "tres_ejes" => TipoCinematica::TresEjes,
                "cabezal_ab" => TipoCinematica::CabezalAB,
                "mesa_ab" => TipoCinematica::MesaAB,
                "mixta" => TipoCinematica::Mixta,
                _ => return Err(inval),
            }
        }
        "cambio" => {
            m.cambio = match v {
                "ninguno" => CambioHerramienta::Ninguno,
                "manual" => CambioHerramienta::Manual,
                "automatico" | "automático" => CambioHerramienta::Automatico,
                "cabezal_fijo" => CambioHerramienta::CabezalFijo,
                _ => return Err(inval),
            }
        }
        "almacen" | "almacén" => {
            m.almacen = v.parse().map_err(|_| inval)?;
        }
        // eje = X [min max]  |  eje = A Z [min max] cabezal|mesa [continuo]
        "eje" => {
            if !*con_ejes {
                m.ejes.ejes = ListaFija::nueva();
                *con_ejes = true;
            }
            let mut p = v.split_whitespace();
            let eje = p.next().and_then(leer_eje).ok_or(inval)?;
            let mut e = EjeConfigurado::nuevo(eje);
            let mut resto: [&str; 6] = [""; 6];
            let mut k = 0;
            for t in p {
                if k == resto.len() {
                    return Err(inval);
                }
                resto[k] = t;
                k += 1;
            }
            let mut i = 0;
            if eje.es_rotativo() {
                e.eje_rotacion = Some(resto.first().copied().and_then(leer_eje).filter(|g| g.es_cartesiano()).ok_or(inval)?);
                i = 1;
            }
            if i + 1 < k && leer_decimal(resto[i]).is_some() {
                e.rango = Some(crate::maquina::RangoEje { minimo: q(resto[i])?, maximo: q(resto[i + 1])? });
                i += 2;
            }
            while i < k {
                match resto[i] {
                    "cabezal" => e.montaje = Some(MontajeRotativo::Cabezal),
                    "mesa" => e.montaje = Some(MontajeRotativo::Mesa),
                    "continuo" => e.continua = true,
                    _ => return Err(inval),
                }
                i += 1;
            }
            m.ejes.ejes.agregar(e).map_err(|_| llena)?;
        }
        // puesto = T orientación [ángulo de la sierra] dx dy dz
        "puesto" => {
            let mut p = v.split_whitespace();
            let t: u32 = p.next().and_then(|t| t.trim_start_matches(['T', 't']).parse().ok()).ok_or(inval)?;
            let orientacion = match p.next().ok_or(inval)? {
                "vertical" => Orientacion::Vertical,
                "+x" => Orientacion::Horizontal(Sentido::MasX),
                "-x" => Orientacion::Horizontal(Sentido::MenosX),
                "+y" => Orientacion::Horizontal(Sentido::MasY),
                "-y" => Orientacion::Horizontal(Sentido::MenosY),
                "sierra" => Orientacion::Sierra { angulo: q(p.next().ok_or(inval)?)? },
                _ => return Err(inval),
            };
            let mut d = [Q64::CERO; 3];
            for x in d.iter_mut() {
                *x = q(p.next().ok_or(inval)?)?;
            }
            if p.next().is_some() {
                return Err(inval);
            }
            let puesto = PuestoHerramienta::nuevo(t, orientacion, Punto3::new(d[0], d[1], d[2]));
            m.puestos.agregar(puesto).map_err(|_| llena)?;
        }
        // grupo = nombre simultaneo|individual T…
        "grupo" => {
            let mut p = v.split_whitespace();
            let n = p.next().and_then(nombre).ok_or(inval)?;
            let modo = match p.next().ok_or(inval)? {
                "simultaneo" | "simultáneo" => ModoGrupo::Simultaneo,
                "individual" => ModoGrupo::Individual,
                _ => return Err(inval),
            };
            let mut g = GrupoCabezales { nombre: n, puestos: ListaFija::nueva(), modo };
            for t in p {
                let t: u32 = t.trim_start_matches(['T', 't']).parse().map_err(|_| inval)?;
                g.puestos.agregar(t).map_err(|_| llena)?;
            }
            m.grupos.agregar(g).map_err(|_| llena)?;
        }
        // zona = nombre x0 y0 z0 x1 y1 z1
        "zona" => {
            let mut p = v.split_whitespace();
            let n = p.next().and_then(nombre).ok_or(inval)?;
            let mut c = [Q64::CERO; 6];
            for x in c.iter_mut() {
                *x = q(p.next().ok_or(inval)?)?;
            }
            if p.next().is_some() {
                return Err(inval);
            }
            let z = ZonaSeguridad { nombre: n, limites: Caja3::new(Punto3::new(c[0], c[1], c[2]), Punto3::new(c[3], c[4], c[5])) };
            m.zonas_seguridad.agregar(z).map_err(|_| llena)?;
        }
        _ => return Err(TipoErrorMaquinas::ClaveDesconocida),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::maquina::Alcance;
    use std::string::String;

    const ROUTER: &str = "\
# taller
[Router grande]
clase = pantografo
cinematica = tres_ejes
cambio = automatico
eje = X 0 2800
eje = Y 0 1300
eje = Z -150 0
puesto = 1 vertical 0 0 0
puesto = 21 +x 0 -32 -50
puesto = 22 -x 0 32 -50
puesto = 23 +y 32 0 -50
puesto = T24 -y -32 0 -50
puesto = 30 sierra 90 0 0 -60
grupo = Perforado simultaneo 21 22
zona = Grampas 0 0 -20 100 1300 0

[Cinco ejes]
clase = fresadora
cinematica = cabezal_ab
cambio = manual
eje = X 0 1000
eje = Y 0 600
eje = Z -400 0
eje = A Z 0 360 cabezal continuo
eje = B X -90 90 cabezal

[Torno]
clase = torno
eje = X 0 200
eje = Z -500 0
";

    fn texto(m: &Maquinas) -> String {
        let mut t = String::new();
        m.escribir(|b| t.push_str(core::str::from_utf8(b).unwrap()));
        t
    }

    #[test]
    fn de_fabrica_fresadora_y_router() {
        let m = Maquinas::de_fabrica();
        assert_eq!(m.len(), 3);
        assert_eq!(m.get(0).unwrap().clase, Clase::Fresadora);
        let c = m.buscar("centro de mecanizado").unwrap();
        assert!(c.con_almacen() && c.almacen == 24 && c.clase == Clase::Fresadora);
        assert!(texto(&m).contains("almacen = 24"), "{}", texto(&m));
        assert_eq!(m.buscar("router").unwrap().clase, Clase::Router);
        let leida = Maquinas::leer(texto(&m).as_bytes()).unwrap();
        assert_eq!(leida, m, "{}", texto(&m));
    }

    #[test]
    fn lee_y_escribe_ida_y_vuelta() {
        let m = Maquinas::leer(ROUTER.as_bytes()).unwrap();
        assert_eq!(m.len(), 3);
        let r = m.buscar("Router grande").unwrap();
        assert_eq!(r.clase, Clase::Router, "pantógrafo es router");
        assert_eq!(r.puestos.len(), 6);
        assert_eq!(r.puesto(24).unwrap().orientacion, Orientacion::Horizontal(Sentido::MenosY));
        assert_eq!(r.puesto(21).unwrap().desplazamiento, Punto3::de_enteros(0, -32, -50));
        assert_eq!(r.grupos.len(), 1);
        let t = m.buscar("torno").unwrap();
        assert_eq!(t.clase, Clase::Torno);
        assert!(!t.ejes.tiene(EjeMaquina::Y));
        let escrito = texto(&m);
        assert_eq!(Maquinas::leer(escrito.as_bytes()).unwrap(), m, "{escrito}");
    }

    #[test]
    fn que_caras_alcanza_cada_una() {
        let m = Maquinas::leer(ROUTER.as_bytes()).unwrap();
        let (arriba, abajo) = ([0, 0, 1], [0, 0, -1]);
        let (frente, atras, izq, der) = ([0, -1, 0], [0, 1, 0], [-1, 0, 0], [1, 0, 0]);
        // De fábrica: solo arriba.
        let f = Maquinas::de_fabrica();
        let fresadora = f.get(0).unwrap();
        assert_eq!(fresadora.alcanza(arriba), Some(Alcance::Husillo));
        for n in [abajo, frente, atras, izq, der] {
            assert_eq!(fresadora.alcanza(n), None, "{n:?}");
        }
        // El router con mechas horizontales: los cuatro cantos, cada uno con la mecha que apunta
        // contra él (la cara de la derecha, +X, con la que apunta a −X).
        let r = m.buscar("Router grande").unwrap();
        assert_eq!(r.alcanza(der), Some(Alcance::Puesto(22)));
        assert_eq!(r.alcanza(izq), Some(Alcance::Puesto(21)));
        assert_eq!(r.alcanza(atras), Some(Alcance::Puesto(24)));
        assert_eq!(r.alcanza(frente), Some(Alcance::Puesto(23)));
        assert_eq!(r.alcanza(abajo), None, "la cara apoyada, nunca");
        // El cabezal que gira e inclina ±90: los cuatro cantos.
        let c = m.buscar("Cinco ejes").unwrap();
        for n in [frente, atras, izq, der] {
            assert_eq!(c.alcanza(n), Some(Alcance::Cabezal), "{n:?}");
        }
        // Solo inclinación alrededor de X (sin giro): frente y atrás, no los costados.
        let mut solo_b = c.clone();
        solo_b.ejes.ejes = ListaFija::de(&[
            EjeConfigurado::nuevo(EjeMaquina::X),
            EjeConfigurado::nuevo(EjeMaquina::Y),
            EjeConfigurado::nuevo(EjeMaquina::Z),
            EjeConfigurado::rotativo_con_rango(EjeMaquina::B, EjeMaquina::X, Q64::de_entero(-90), Q64::de_entero(90)).con_montaje_y_pivote(MontajeRotativo::Cabezal, Punto3::ORIGEN),
        ]);
        solo_b.ejes.cinematica = TipoCinematica::Mixta;
        assert_eq!(solo_b.validar(), Ok(()));
        assert_eq!(solo_b.alcanza(frente), Some(Alcance::Cabezal));
        assert_eq!(solo_b.alcanza(atras), Some(Alcance::Cabezal));
        assert_eq!(solo_b.alcanza(izq), None);
        // Inclina solo para un lado (0 a 90): una sola de las dos.
        let mut medio = solo_b.clone();
        medio.ejes.ejes = ListaFija::de(&[
            EjeConfigurado::nuevo(EjeMaquina::X),
            EjeConfigurado::nuevo(EjeMaquina::Y),
            EjeConfigurado::nuevo(EjeMaquina::Z),
            EjeConfigurado::rotativo_con_rango(EjeMaquina::B, EjeMaquina::X, Q64::CERO, Q64::de_entero(90)).con_montaje_y_pivote(MontajeRotativo::Cabezal, Punto3::ORIGEN),
        ]);
        let (a, b) = (medio.alcanza(frente), medio.alcanza(atras));
        assert!(a.is_some() != b.is_some(), "{a:?} {b:?}");
        // La mesa que inclina: lo mismo, girando la pieza.
        let mut mesa = medio.clone();
        mesa.ejes.ejes = ListaFija::de(&[
            EjeConfigurado::nuevo(EjeMaquina::X),
            EjeConfigurado::nuevo(EjeMaquina::Y),
            EjeConfigurado::nuevo(EjeMaquina::Z),
            EjeConfigurado::rotativo_con_rango(EjeMaquina::A, EjeMaquina::X, Q64::CERO, Q64::de_entero(90)).con_montaje_y_pivote(MontajeRotativo::Mesa, Punto3::ORIGEN),
        ]);
        let (am, bm) = (mesa.alcanza(frente), mesa.alcanza(atras));
        assert!(am == Some(Alcance::Mesa) || bm == Some(Alcance::Mesa), "{am:?} {bm:?}");
        assert_ne!(am.is_some(), bm.is_some(), "la mesa gira la pieza: la cara opuesta a la del cabezal");
        assert_eq!(a.is_some(), bm.is_some(), "{a:?} {bm:?}");
        // El torno no trabaja por caras.
        assert_eq!(m.buscar("Torno").unwrap().alcanza(arriba), None);
    }

    #[test]
    fn errores_con_su_linea() {
        let e = |t: &str| Maquinas::leer(t.as_bytes()).unwrap_err();
        assert_eq!(e("clase = router\n"), ErrorMaquinas { linea: 1, tipo: TipoErrorMaquinas::FueraDeMaquina });
        assert_eq!(e("[A]\nclase = avion\n").tipo, TipoErrorMaquinas::ValorInvalido);
        assert_eq!(e("[A]\ncolor = rojo\n").tipo, TipoErrorMaquinas::ClaveDesconocida);
        assert_eq!(e("[A]\n[a]\n"), ErrorMaquinas { linea: 2, tipo: TipoErrorMaquinas::NombreRepetido });
        assert_eq!(e("[A]\npuesto = 3 arriba 0 0 0\n").tipo, TipoErrorMaquinas::ValorInvalido);
        assert_eq!(e("[A]\npuesto = 3 +x 0 0\n").tipo, TipoErrorMaquinas::ValorInvalido, "faltan medidas");
        assert_eq!(e("[A]\neje = A 0 360 cabezal\n").tipo, TipoErrorMaquinas::ValorInvalido, "rotativo sin su giro");
        assert_eq!(e("[A]\ncambio = automatico\n"), ErrorMaquinas { linea: 1, tipo: TipoErrorMaquinas::Maquina(ErrorMaquina::AutomaticoSinPuestos) });
        assert_eq!(e("[A]\neje = X 0 100\neje = Z -50 0\n").tipo, TipoErrorMaquinas::Maquina(ErrorMaquina::FaltaEje(EjeMaquina::Y)));
        assert_eq!(e("[A]\ngrupo = G simultaneo 1 2\n").tipo, TipoErrorMaquinas::Maquina(ErrorMaquina::GrupoTInexistente(Nombre::nuevo("G"), 1)));
        let mut cinco = String::new();
        for k in 0..5 {
            cinco.push_str(&std::format!("[M{k}]\n"));
        }
        assert_eq!(e(&cinco), ErrorMaquinas { linea: 5, tipo: TipoErrorMaquinas::Llena });
        assert_eq!(std::format!("{}", e("[A]\ncolor = rojo\n")), "línea 2: clave desconocida");
    }
}
