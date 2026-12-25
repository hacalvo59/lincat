//! El perfil de una herramienta: su media silueta, girada sobre el eje. No todas las
//! herramientas son cilindros rectos: hay fresas de bola, en V, moldureras con rodamiento,
//! de cola de milano, de perfil… Todas se describen igual: una fila de tramos que suben desde la
//! punta, cada uno con su parte (filo, cuerpo, vástago o rodamiento), su largo en el eje, el
//! radio con que termina y su forma (recto o arco). Girada sobre el eje, es la herramienta.
//!
//! Las comunes (plana, de bola, de punta redondeada, en V, broca) se arman solas desde la ficha
//! ([`Perfil::de_herramienta`]); las especiales se escriben tramo por tramo.
//!
//! Medidas en mm, Q64.64. `z` = distancia a la punta por el eje; `r` = radio.

use crate::herramienta::{Herramienta, TipoPunta};
use core::fmt;
use motor::q64::Q64;

/// Los tramos de un perfil, como mucho.
pub const MAX_TRAMOS: usize = 12;

/// Qué parte de la herramienta es un tramo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parte {
    /// Corta.
    Filo,
    /// Une el filo con el vástago (no corta).
    Cuerpo,
    /// Lo que entra en la pinza.
    Vastago,
    /// El rodamiento que copia el borde (no corta: apoya).
    Rodamiento,
}

pub const PARTES: [(Parte, &str); 4] = [(Parte::Filo, "filo"), (Parte::Cuerpo, "cuerpo"), (Parte::Vastago, "vastago"), (Parte::Rodamiento, "rodamiento")];

impl Parte {
    pub fn clave(self) -> &'static str {
        PARTES.iter().find(|(p, _)| *p == self).map(|(_, c)| *c).unwrap_or("filo")
    }
}

/// La forma de un tramo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forma {
    Recta,
    /// Un arco de `radio`. Convexo: abombado hacia afuera (la bola de una fresa esférica);
    /// cóncavo: hundido hacia adentro (una moldurera de media caña).
    Arco { radio: Q64, convexo: bool },
}

/// Un tramo: desde donde terminó el anterior, sube `largo` por el eje y termina con `radio`.
/// Un tramo de largo cero es un escalón (sale o entra en el mismo lugar del eje).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tramo {
    pub parte: Parte,
    pub largo: Q64,
    pub radio: Q64,
    pub forma: Forma,
}

impl Tramo {
    pub const fn recto(parte: Parte, largo: Q64, radio: Q64) -> Self {
        Self { parte, largo, radio, forma: Forma::Recta }
    }
    pub const fn arco(parte: Parte, largo: Q64, radio: Q64, radio_arco: Q64, convexo: bool) -> Self {
        Self { parte, largo, radio, forma: Forma::Arco { radio: radio_arco, convexo } }
    }
}

/// Qué está mal en un perfil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorPerfil {
    /// Más de [`MAX_TRAMOS`].
    Lleno,
    /// Sin ningún tramo de filo.
    SinFilo,
    /// Un largo o un radio negativo.
    Negativo,
    /// Un arco sin largo, o cuyo radio no alcanza para unir sus puntas.
    ArcoImposible,
    /// Un arco que da la vuelta hacia atrás en el eje (no es una silueta girada).
    ArcoVuelve,
}

impl fmt::Display for ErrorPerfil {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErrorPerfil::Lleno => "el perfil admite hasta 12 tramos",
            ErrorPerfil::SinFilo => "el perfil necesita al menos un tramo de filo",
            ErrorPerfil::Negativo => "los largos y los radios del perfil no pueden ser negativos",
            ErrorPerfil::ArcoImposible => "un arco del perfil necesita largo y un radio que alcance a unir sus puntas",
            ErrorPerfil::ArcoVuelve => "un arco del perfil no puede volver hacia la punta",
        })
    }
}

/// La media silueta de una herramienta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Perfil {
    /// El radio en la punta (z = 0): cero en una punta que termina en el eje; el de la
    /// herramienta en una fresa plana (el fondo es una cara plana).
    pub radio_punta: Q64,
    tramos: [Tramo; MAX_TRAMOS],
    n: u8,
}

/// Un arco ya resuelto: su centro en (z, r), su radio y hacia qué lado está la silueta.
struct ArcoResuelto {
    cz: Q64,
    cr: Q64,
    radio: Q64,
    convexo: bool,
}

impl Perfil {
    pub const fn vacio(radio_punta: Q64) -> Self {
        Self { radio_punta, tramos: [Tramo::recto(Parte::Filo, Q64::CERO, Q64::CERO); MAX_TRAMOS], n: 0 }
    }

    pub fn agregar(&mut self, t: Tramo) -> Result<(), ErrorPerfil> {
        if self.n as usize == MAX_TRAMOS {
            return Err(ErrorPerfil::Lleno);
        }
        self.tramos[self.n as usize] = t;
        self.n += 1;
        Ok(())
    }

    pub fn tramos(&self) -> &[Tramo] {
        &self.tramos[..self.n as usize]
    }

    /// Cada tramo con dónde empieza: `(z0, r0, tramo)`.
    pub fn con_inicio(&self) -> impl Iterator<Item = (Q64, Q64, &Tramo)> + '_ {
        let mut z = Q64::CERO;
        let mut r = self.radio_punta;
        self.tramos().iter().map(move |t| {
            let inicio = (z, r, t);
            z = z + t.largo;
            r = t.radio;
            inicio
        })
    }

    /// El largo entero, de la punta al final del último tramo.
    pub fn largo(&self) -> Q64 {
        self.tramos().iter().fold(Q64::CERO, |a, t| a + t.largo)
    }

    /// Hasta dónde llega el filo desde la punta (el final de su último tramo).
    pub fn largo_filo(&self) -> Q64 {
        let mut hasta = Q64::CERO;
        for (z0, _, t) in self.con_inicio() {
            if t.parte == Parte::Filo {
                hasta = z0 + t.largo;
            }
        }
        hasta
    }

    /// El radio más grande de una parte (el diámetro de corte, si es el filo). Mira las puntas
    /// de los tramos y la panza de los arcos convexos.
    pub fn radio_mayor(&self, parte: Parte) -> Q64 {
        let mut mayor = Q64::CERO;
        for (z0, r0, t) in self.con_inicio() {
            if t.parte == parte {
                mayor = mayor.max(r0.max(t.radio));
                if let Some(a) = self.resolver(z0, r0, t) {
                    if a.convexo && a.cz >= z0 && a.cz <= z0 + t.largo {
                        mayor = mayor.max(a.cr + a.radio);
                    }
                }
            }
        }
        mayor
    }

    /// El centro del arco del tramo que empieza en (z0, r0), si es un arco que se puede.
    fn resolver(&self, z0: Q64, r0: Q64, t: &Tramo) -> Option<ArcoResuelto> {
        let Forma::Arco { radio, convexo } = t.forma else { return None };
        let (dz, dr) = (t.largo, t.radio - r0);
        let cuerda2 = dz * dz + dr * dr;
        let cuerda = cuerda2.raiz();
        if cuerda <= Q64::CERO || radio <= Q64::CERO {
            return None;
        }
        let mitad = cuerda.mul(Q64::MEDIO);
        if radio < mitad - Q64::de_fraccion(1, 1_000_000) {
            return None;
        }
        let h = (radio * radio - mitad * mitad).max(Q64::CERO).raiz();
        // La normal derecha de la cuerda (yendo hacia arriba) mira hacia adentro de la
        // herramienta: ahí está el centro de un arco convexo; el de uno cóncavo, del otro lado.
        let (nz, nr) = (dr.dividir(cuerda)?, (-dz).dividir(cuerda)?);
        let s = if convexo { h } else { -h };
        Some(ArcoResuelto { cz: z0 + dz.mul(Q64::MEDIO) + nz * s, cr: r0 + dr.mul(Q64::MEDIO) + nr * s, radio, convexo })
    }

    /// El radio de la silueta a `z` de la punta (`None` fuera de la herramienta). En un escalón,
    /// el mayor de los dos.
    pub fn radio_a(&self, z: Q64) -> Option<Q64> {
        if z < Q64::CERO || z > self.largo() {
            return None;
        }
        let mut hallado: Option<Q64> = None;
        for (z0, r0, t) in self.con_inicio() {
            let z1 = z0 + t.largo;
            if z < z0 || z > z1 {
                continue;
            }
            let r = if t.largo == Q64::CERO {
                r0.max(t.radio)
            } else if let Some(a) = self.resolver(z0, r0, t) {
                let d = z - a.cz;
                let s = (a.radio * a.radio - d * d).max(Q64::CERO).raiz();
                if a.convexo { a.cr + s } else { a.cr - s }
            } else {
                let f = (z - z0).dividir(t.largo).unwrap_or(Q64::CERO);
                r0 + (t.radio - r0) * f
            };
            hallado = Some(hallado.map_or(r, |h| h.max(r)));
        }
        hallado.or(if self.tramos().is_empty() && z == Q64::CERO { Some(self.radio_punta) } else { None })
    }

    pub fn validar(&self) -> Result<(), ErrorPerfil> {
        if !self.tramos().iter().any(|t| t.parte == Parte::Filo) {
            return Err(ErrorPerfil::SinFilo);
        }
        if self.radio_punta < Q64::CERO {
            return Err(ErrorPerfil::Negativo);
        }
        for (z0, r0, t) in self.con_inicio() {
            if t.largo < Q64::CERO || t.radio < Q64::CERO {
                return Err(ErrorPerfil::Negativo);
            }
            if let Forma::Arco { .. } = t.forma {
                let a = self.resolver(z0, r0, t).ok_or(ErrorPerfil::ArcoImposible)?;
                // El centro tiene que quedar a lo alto del tramo: si no, el arco vuelve.
                let tol = Q64::de_fraccion(1, 1_000_000);
                if a.cz < z0 - tol || a.cz > z0 + t.largo + tol {
                    return Err(ErrorPerfil::ArcoVuelve);
                }
            }
        }
        Ok(())
    }

    /// La silueta como puntos (z, r), de la punta para arriba: el primero es (0, radio en la
    /// punta) y cada arco va en `partes_arco` rectas. Lo usa el dibujo de la herramienta.
    pub fn puntos(&self, partes_arco: u32, mut f: impl FnMut(Q64, Q64, Parte)) {
        let primera = self.tramos().first().map_or(Parte::Filo, |t| t.parte);
        f(Q64::CERO, self.radio_punta, primera);
        for (z0, r0, t) in self.con_inicio() {
            match self.resolver(z0, r0, t) {
                Some(_) => {
                    let n = partes_arco.max(1) as i64;
                    for k in 1..=n {
                        let z = z0 + t.largo.mul(Q64::de_fraccion(k, n));
                        let r = if k == n { t.radio } else { self.radio_a_en(z0, r0, t, z) };
                        f(z, r, t.parte);
                    }
                }
                None => f(z0 + t.largo, t.radio, t.parte),
            }
        }
    }

    /// El radio a `z` dentro de un arco ya conocido.
    fn radio_a_en(&self, z0: Q64, r0: Q64, t: &Tramo, z: Q64) -> Q64 {
        match self.resolver(z0, r0, t) {
            Some(a) => {
                let d = z - a.cz;
                let s = (a.radio * a.radio - d * d).max(Q64::CERO).raiz();
                if a.convexo { a.cr + s } else { a.cr - s }
            }
            None => t.radio,
        }
    }

    /// El perfil de una herramienta común, armado desde su ficha: la punta (plana, de bola,
    /// redondeada o cónica), el filo hasta su largo y, si se sabe el cuerpo, la bajada al
    /// vástago y el vástago hasta el largo total.
    pub fn de_herramienta(h: &Herramienta, cuerpo: Option<Cuerpo>) -> Perfil {
        let r = h.radio();
        let lc = h.longitud_corte;
        let mut p;
        let mut subido = Q64::CERO;
        match h.tipo_punta {
            TipoPunta::Plana => {
                p = Perfil::vacio(r);
            }
            TipoPunta::Esferica { radio } => {
                // Bola entera (radio = el de la herramienta) o punta redondeada (más chico).
                p = Perfil::vacio(r - radio);
                let _ = p.agregar(Tramo::arco(Parte::Filo, radio, r, radio, true));
                subido = radio;
            }
            TipoPunta::Pasante { angulo, longitud } => {
                // El cono llega hasta el radio de la herramienta o hasta su largo de punta.
                let medio = angulo.mul_div(Q64::PI, Q64::de_entero(180)).mul(Q64::MEDIO);
                let tan = medio.sin().dividir(medio.cos()).unwrap_or(Q64::UNO);
                let alto = r.dividir(tan).unwrap_or(longitud).min(longitud);
                p = Perfil::vacio(Q64::CERO);
                let _ = p.agregar(Tramo::recto(Parte::Filo, alto, (alto * tan).min(r)));
                subido = alto;
            }
        }
        if lc > subido {
            let _ = p.agregar(Tramo::recto(Parte::Filo, lc - subido, r));
        }
        if let Some(c) = cuerpo {
            let rv = c.diametro_vastago.mul(Q64::MEDIO);
            let resto = c.largo_total - lc;
            if resto > Q64::CERO {
                // La bajada (o subida) al vástago: un cono corto de 30° de lado, que no pase de
                // la mitad de lo que queda.
                let paso = (r - rv).abs();
                let alto = if paso == Q64::CERO { Q64::CERO } else { paso.mul(Q64::de_fraccion(173, 100)).min(resto.mul(Q64::MEDIO)) };
                if alto > Q64::CERO {
                    let _ = p.agregar(Tramo::recto(Parte::Cuerpo, alto, rv));
                }
                let _ = p.agregar(Tramo::recto(Parte::Vastago, resto - alto, rv));
            }
        }
        p
    }
}

/// El cuerpo de una herramienta: su largo total (de la punta al final del vástago) y el
/// diámetro del vástago (lo que toma la pinza).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cuerpo {
    pub largo_total: Q64,
    pub diametro_vastago: Q64,
}

/// Hacia dónde saca la viruta la hélice del filo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SentidoHelice {
    /// Sube la viruta (limpia el agujero; puede levantar la chapa de arriba).
    Arriba,
    /// La empuja para abajo (borde de arriba limpio; aprieta la pieza contra la mesa).
    Abajo,
    /// Las dos: abajo en la punta y arriba más arriba (los dos bordes limpios, para placas).
    Compresion,
    /// Filos rectos, sin hélice.
    Recta,
}

pub const SENTIDOS_HELICE: [(SentidoHelice, &str); 4] =
    [(SentidoHelice::Arriba, "arriba"), (SentidoHelice::Abajo, "abajo"), (SentidoHelice::Compresion, "compresion"), (SentidoHelice::Recta, "recta")];

/// La hélice del filo: su sentido y su ángulo con el eje (grados; recta = 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Helice {
    pub sentido: SentidoHelice,
    pub angulo: Q64,
}

/// El recubrimiento del filo (le da el color).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Recubrimiento {
    /// Sin recubrimiento: el color del metal.
    #[default]
    Ninguno,
    /// Nitruro de titanio: dorado.
    TiN,
    /// Carbonitruro de titanio: gris azulado.
    TiCN,
    /// Nitruro de titanio y aluminio: violeta oscuro.
    TiAlN,
    /// Nitruro de aluminio y titanio: casi negro.
    AlTiN,
    /// Carbono tipo diamante: negro brillante.
    Dlc,
    /// Diamante: gris claro, casi blanco.
    Diamante,
}

pub const RECUBRIMIENTOS: [(Recubrimiento, &str); 7] = [
    (Recubrimiento::Ninguno, "ninguno"),
    (Recubrimiento::TiN, "tin"),
    (Recubrimiento::TiCN, "ticn"),
    (Recubrimiento::TiAlN, "tialn"),
    (Recubrimiento::AlTiN, "altin"),
    (Recubrimiento::Dlc, "dlc"),
    (Recubrimiento::Diamante, "diamante"),
];

impl Recubrimiento {
    pub fn clave(self) -> &'static str {
        RECUBRIMIENTOS.iter().find(|(r, _)| *r == self).map(|(_, c)| *c).unwrap_or("ninguno")
    }

    /// El color del filo (RGB), para el dibujo de la herramienta.
    pub const fn color(self) -> u32 {
        match self {
            Recubrimiento::Ninguno => 0xB8_BC_C2,
            Recubrimiento::TiN => 0xD4_AF_37,
            Recubrimiento::TiCN => 0x7A_80_9A,
            Recubrimiento::TiAlN => 0x5B_4A_6E,
            Recubrimiento::AlTiN => 0x32_32_38,
            Recubrimiento::Dlc => 0x22_22_26,
            Recubrimiento::Diamante => 0xD6_DE_E4,
        }
    }
}

/// La forma de una plaquita (las fresas planeadoras y las de plaquitas).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormaPlaquita {
    Redonda,
    Cuadrada,
    Triangular,
    Rombica,
}

pub const FORMAS_PLAQUITA: [(FormaPlaquita, &str); 4] =
    [(FormaPlaquita::Redonda, "redonda"), (FormaPlaquita::Cuadrada, "cuadrada"), (FormaPlaquita::Triangular, "triangular"), (FormaPlaquita::Rombica, "rombica")];

/// Las plaquitas de una fresa: cuántas, de qué forma y el ángulo de ataque (grados, entre el
/// filo y la cara que se planea: 90 corta a escuadra, 45 deja un chaflán).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plaquitas {
    pub cantidad: u32,
    pub forma: FormaPlaquita,
    pub angulo_ataque: Q64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::herramienta::{CorteLateral, Entrada, TipoHerramienta};

    fn n(v: i64) -> Q64 {
        Q64::de_entero(v)
    }
    fn cerca(a: Q64, b: Q64) -> bool {
        (a - b).abs() < Q64::de_fraccion(1, 1_000_000)
    }

    #[test]
    fn la_fresa_plana_y_su_cuerpo() {
        let h = Herramienta::nueva("Fresa plana 8", TipoHerramienta::Fresa, n(8), n(20), TipoPunta::Plana, CorteLateral::Si, Entrada::Helicoidal);
        let p = Perfil::de_herramienta(&h, Some(Cuerpo { largo_total: n(60), diametro_vastago: n(6) }));
        assert_eq!(p.validar(), Ok(()));
        assert_eq!(p.radio_punta, n(4), "el fondo es plano");
        assert_eq!(p.largo(), n(60));
        assert_eq!(p.largo_filo(), n(20));
        assert_eq!(p.radio_mayor(Parte::Filo), n(4));
        assert_eq!(p.radio_mayor(Parte::Vastago), n(3));
        assert_eq!(p.radio_a(n(10)), Some(n(4)));
        assert_eq!(p.radio_a(n(50)), Some(n(3)));
        assert_eq!(p.radio_a(n(61)), None);
        // La bajada al vástago: entre los dos radios.
        let medio = p.radio_a(n(20) + Q64::de_fraccion(173, 200)).unwrap();
        assert!(medio > n(3) && medio < n(4), "{medio:?}");
        // Sin cuerpo: solo el filo.
        assert_eq!(Perfil::de_herramienta(&h, None).largo(), n(20));
    }

    #[test]
    fn la_bola_la_punta_redondeada_y_la_v() {
        let bola = Herramienta::nueva("Esférica 6", TipoHerramienta::Fresa, n(6), n(20), TipoPunta::Esferica { radio: n(3) }, CorteLateral::Si, Entrada::Rampa);
        let p = Perfil::de_herramienta(&bola, None);
        assert_eq!(p.validar(), Ok(()));
        // La silueta del perfil es la misma que la de la ficha, punto por punto.
        for k in 0..=40 {
            let z = Q64::de_fraccion(k, 2);
            assert!(cerca(p.radio_a(z).unwrap(), bola.radio_corte_a(z).unwrap()), "bola en z = {z:?}");
        }
        let toro = Herramienta { tipo_punta: TipoPunta::Esferica { radio: n(1) }, ..bola };
        let p = Perfil::de_herramienta(&toro, None);
        assert_eq!(p.validar(), Ok(()));
        assert_eq!(p.radio_punta, n(2), "el fondo plano de la punta redondeada");
        assert!(cerca(p.radio_a(n(1)).unwrap(), n(3)));
        let v = Herramienta::nueva("V 60°", TipoHerramienta::Grabador, n(12), n(12), TipoPunta::Pasante { angulo: n(60), longitud: n(12) }, CorteLateral::Si, Entrada::Directa);
        let p = Perfil::de_herramienta(&v, None);
        assert_eq!(p.validar(), Ok(()));
        for k in 0..=24 {
            let z = Q64::de_fraccion(k, 2);
            assert!(cerca(p.radio_a(z).unwrap(), v.radio_corte_a(z).unwrap()), "V en z = {z:?}");
        }
    }

    #[test]
    fn una_moldurera_con_rodamiento() {
        // Media caña de radio 6 (cóncava), con un rodamiento de Ø12,7 abajo y el vástago de 8.
        let mut p = Perfil::vacio(n(6) + Q64::de_fraccion(35, 100));
        p.agregar(Tramo::recto(Parte::Rodamiento, n(5), n(6) + Q64::de_fraccion(35, 100))).unwrap();
        p.agregar(Tramo::recto(Parte::Cuerpo, Q64::CERO, n(16))).unwrap();
        p.agregar(Tramo::arco(Parte::Filo, n(6), n(10), n(6), false)).unwrap();
        p.agregar(Tramo::recto(Parte::Filo, n(2), n(10))).unwrap();
        p.agregar(Tramo::recto(Parte::Cuerpo, Q64::CERO, n(4))).unwrap();
        p.agregar(Tramo::recto(Parte::Vastago, n(32), n(4))).unwrap();
        assert_eq!(p.validar(), Ok(()));
        assert_eq!(p.radio_mayor(Parte::Filo), n(16));
        assert_eq!(p.radio_mayor(Parte::Rodamiento), n(6) + Q64::de_fraccion(35, 100));
        assert_eq!(p.largo_filo(), n(13));
        // La media caña: en el medio de su arco el radio es 16 − 6 + … (centro en z 11, r 16).
        assert!(cerca(p.radio_a(n(11)).unwrap(), n(10)), "{:?}", p.radio_a(n(11)));
        assert!(cerca(p.radio_a(n(5)).unwrap(), n(16)), "el escalón: el mayor");
        let mut cuantos = 0;
        p.puntos(8, |_, _, _| cuantos += 1);
        assert_eq!(cuantos, 1 + 1 + 1 + 8 + 1 + 1 + 1);
    }

    #[test]
    fn lo_que_no_se_puede() {
        let mut p = Perfil::vacio(Q64::CERO);
        assert_eq!(p.validar(), Err(ErrorPerfil::SinFilo));
        p.agregar(Tramo::arco(Parte::Filo, n(1), n(10), n(2), true)).unwrap();
        assert_eq!(p.validar(), Err(ErrorPerfil::ArcoImposible), "el radio no alcanza a unir las puntas");
        let mut p = Perfil::vacio(Q64::CERO);
        p.agregar(Tramo::arco(Parte::Filo, n(1), n(5), n(30), false)).unwrap();
        assert_eq!(p.validar(), Err(ErrorPerfil::ArcoVuelve));
        let mut p = Perfil::vacio(Q64::CERO);
        for _ in 0..MAX_TRAMOS {
            p.agregar(Tramo::recto(Parte::Filo, n(1), n(1))).unwrap();
        }
        assert_eq!(p.agregar(Tramo::recto(Parte::Filo, n(1), n(1))), Err(ErrorPerfil::Lleno));
    }
}
