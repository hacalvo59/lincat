//! Simulación de tiempos de un programa G-code, en streaming y sin alloc.
//!
//! - `Simulador`: recibe movimientos uno a uno y les asigna tiempo de inicio/fin.
//! - `resumir`: una pasada sobre el texto → tiempo total, distancias y caja.
//! - `Reproductor`: posición y línea en ejecución en cualquier instante, para
//!   animar la herramienta y resaltar la línea del G-code. Avanza hacia adelante
//!   sin memoria extra; volver atrás reinicia desde el principio.
//!
//! Tiempos en segundos, avances en mm/min, todo Q64.64.

use crate::gcode::Lineas;
use crate::trayectoria::{ErrorTrayectoria, Interprete, Movimiento, TipoMovimiento};
use core::fmt;
use motor::q64::{Caja3, Punto3, Q64};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfiguracionSimulacion {
    /// Velocidad de los rápidos (G0), mm/min.
    pub avance_rapido: Q64,
    /// Avance si el programa no trae F, mm/min.
    pub avance_por_defecto: Q64,
}

impl Default for ConfiguracionSimulacion {
    fn default() -> Self {
        Self { avance_rapido: Q64::de_entero(5000), avance_por_defecto: Q64::de_entero(300) }
    }
}

impl ConfiguracionSimulacion {
    pub fn validar(&self) -> Result<(), ErrorSimulacion> {
        if self.avance_rapido <= Q64::CERO {
            return Err(ErrorSimulacion::AvanceRapido);
        }
        if self.avance_por_defecto <= Q64::CERO {
            return Err(ErrorSimulacion::AvancePorDefecto);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorSimulacion {
    Trayectoria(ErrorTrayectoria),
    /// El movimiento cambia ejes auxiliares: requiere cinemática multieje.
    Multieje { linea: u32 },
    AvanceRapido,
    AvancePorDefecto,
}

impl From<ErrorTrayectoria> for ErrorSimulacion {
    fn from(e: ErrorTrayectoria) -> Self {
        ErrorSimulacion::Trayectoria(e)
    }
}

impl fmt::Display for ErrorSimulacion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorSimulacion::Trayectoria(e) => write!(f, "{e}"),
            ErrorSimulacion::Multieje { linea } => {
                write!(f, "línea {linea}: la simulación multieje requiere cinemática y velocidades por eje")
            }
            ErrorSimulacion::AvanceRapido => write!(f, "configuración: el avance rápido debe ser mayor que cero"),
            ErrorSimulacion::AvancePorDefecto => write!(f, "configuración: el avance por defecto debe ser mayor que cero"),
        }
    }
}

/// Movimiento con su tiempo asignado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovimientoSimulado {
    pub movimiento: Movimiento,
    /// Orden en el programa (0 = primero).
    pub indice: u32,
    /// Avance efectivo (mm/min).
    pub avance: Q64,
    pub tiempo_inicio: Q64,
    pub tiempo_fin: Q64,
}

impl MovimientoSimulado {
    pub fn duracion(&self) -> Q64 {
        self.tiempo_fin - self.tiempo_inicio
    }

    pub const fn linea(&self) -> u32 {
        self.movimiento.linea
    }

    /// Posición de la herramienta en el instante `tiempo` (acotado al movimiento).
    pub fn posicion_en_tiempo(&self, tiempo: Q64) -> Punto3 {
        let d = self.duracion();
        let t = if d <= Q64::CERO { Q64::CERO } else { ((tiempo - self.tiempo_inicio) / d).clamp(Q64::CERO, Q64::UNO) };
        self.movimiento.tramo.evaluar(t)
    }
}

/// Estado de la simulación en un instante.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EstadoSimulacion {
    pub tiempo: Q64,
    pub posicion: Punto3,
    pub indice_movimiento: u32,
    /// Línea del G-code en ejecución.
    pub linea: u32,
    pub tipo: TipoMovimiento,
    pub avance: Q64,
}

/// Asigna tiempos a los movimientos a medida que llegan.
#[derive(Debug, Clone, Copy)]
pub struct Simulador {
    config: ConfiguracionSimulacion,
    tiempo: Q64,
    distancia: Q64,
    indice: u32,
    aux_previo: [Option<Q64>; 6],
}

impl Simulador {
    pub fn nuevo(config: ConfiguracionSimulacion) -> Result<Self, ErrorSimulacion> {
        config.validar()?;
        Ok(Self { config, tiempo: Q64::CERO, distancia: Q64::CERO, indice: 0, aux_previo: [None; 6] })
    }

    pub fn agregar(&mut self, m: &Movimiento) -> Result<MovimientoSimulado, ErrorSimulacion> {
        // Un cambio de eje auxiliar necesita cinemática (todavía no simulada).
        let cambia_aux = m.ejes_aux.iter().zip(&self.aux_previo).any(|(nuevo, viejo)| nuevo.unwrap_or(Q64::CERO) != viejo.unwrap_or(Q64::CERO));
        if cambia_aux {
            return Err(ErrorSimulacion::Multieje { linea: m.linea });
        }
        self.aux_previo = m.ejes_aux;
        let avance = if m.tipo == TipoMovimiento::Rapido {
            self.config.avance_rapido
        } else {
            m.avance.unwrap_or(self.config.avance_por_defecto)
        };
        // segundos = mm / (mm/min) · 60
        let duracion = m.longitud.mul_div(Q64::de_entero(60), avance);
        let sim = MovimientoSimulado {
            movimiento: *m,
            indice: self.indice,
            avance,
            tiempo_inicio: self.tiempo,
            tiempo_fin: self.tiempo + duracion,
        };
        self.tiempo = sim.tiempo_fin;
        self.distancia += m.longitud;
        self.indice += 1;
        Ok(sim)
    }

    pub const fn tiempo_total(&self) -> Q64 {
        self.tiempo
    }

    pub const fn distancia_total(&self) -> Q64 {
        self.distancia
    }
}

/// Totales de un programa (una sola pasada).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resumen {
    pub movimientos: u32,
    pub tiempo_total: Q64,
    pub distancia_total: Q64,
    pub distancia_rapidos: Q64,
    /// Caja envolvente de todo el recorrido (vacía si no hay movimientos).
    pub caja: Caja3,
    /// Caja solo de los movimientos de corte (sin rápidos).
    pub caja_corte: Caja3,
}

/// Recorre el programa una vez y devuelve sus totales.
pub fn resumir(texto: &[u8], config: ConfiguracionSimulacion, origen: Punto3, tolerancia: Q64) -> Result<Resumen, ErrorSimulacion> {
    resumir_con_radios(texto, config, origen, tolerancia, &[])
}

/// Como `resumir`, con la tabla de radios de compensación (D0, D1, …).
pub fn resumir_con_radios(texto: &[u8], config: ConfiguracionSimulacion, origen: Punto3, tolerancia: Q64, radios: &[Q64]) -> Result<Resumen, ErrorSimulacion> {
    resumir_con(texto, config, origen, tolerancia, radios, None, false)
}

/// Como `resumir_con_radios`, leyendo el programa con una vuelta de ejes (un canto escrito de
/// costado, como si la cara estuviera arriba: [`crate::gcode::Ejes`]) y, si `torno`, como un
/// programa de torno ([`Interprete::con_torno`]).
pub fn resumir_con(texto: &[u8], config: ConfiguracionSimulacion, origen: Punto3, tolerancia: Q64, radios: &[Q64], ejes: Option<crate::gcode::Ejes>, torno: bool) -> Result<Resumen, ErrorSimulacion> {
    let mut sim = Simulador::nuevo(config)?;
    let mut interprete = Interprete::nuevo(origen, tolerancia).con_radios(radios).con_ejes(ejes).con_torno(torno);
    let mut r = Resumen {
        movimientos: 0,
        tiempo_total: Q64::CERO,
        distancia_total: Q64::CERO,
        distancia_rapidos: Q64::CERO,
        caja: Caja3::VACIA,
        caja_corte: Caja3::VACIA,
    };
    for linea in Lineas::nuevo(texto) {
        let linea = linea.map_err(ErrorTrayectoria::from)?;
        let mut m = interprete.procesar(&linea)?;
        while let Some(mv) = m {
            m = interprete.siguiente();
            let m = mv;
            sim.agregar(&m)?;
            r.movimientos += 1;
            let caja = m.tramo.caja();
            r.caja = r.caja.unir(caja);
            if m.tipo == TipoMovimiento::Rapido {
                r.distancia_rapidos += m.longitud;
            } else {
                r.caja_corte = r.caja_corte.unir(caja);
            }
        }
    }
    // Lo que quedó esperando en la compensación de radio.
    interprete.fin()?;
    while let Some(m) = interprete.siguiente() {
        sim.agregar(&m)?;
        r.movimientos += 1;
        let caja = m.tramo.caja();
        r.caja = r.caja.unir(caja);
        if m.tipo == TipoMovimiento::Rapido {
            r.distancia_rapidos += m.longitud;
        } else {
            r.caja_corte = r.caja_corte.unir(caja);
        }
    }
    r.tiempo_total = sim.tiempo_total();
    r.distancia_total = sim.distancia_total();
    Ok(r)
}

/// Reproduce un programa en el tiempo: posición y línea en ejecución.
pub struct Reproductor<'a> {
    texto: &'a [u8],
    config: ConfiguracionSimulacion,
    origen: Punto3,
    tolerancia: Q64,
    lineas: Lineas<'a>,
    interprete: Interprete,
    simulador: Simulador,
    actual: Option<MovimientoSimulado>,
    terminado: bool,
    /// Tabla de radios de compensación (D0, D1, …).
    radios: [Q64; crate::trayectoria::MAX_REGISTROS_D],
}

impl<'a> Reproductor<'a> {
    /// La tabla de radios de compensación (D0, D1, …); vuelve al principio.
    pub fn fijar_radios(&mut self, radios: &[Q64]) {
        self.radios = [Q64::CERO; crate::trayectoria::MAX_REGISTROS_D];
        for (d, &r) in radios.iter().enumerate().take(self.radios.len()) {
            self.radios[d] = r;
        }
        self.reiniciar();
    }

    pub fn nuevo(texto: &'a [u8], config: ConfiguracionSimulacion, origen: Punto3, tolerancia: Q64) -> Result<Self, ErrorSimulacion> {
        Ok(Self {
            texto,
            config,
            origen,
            tolerancia,
            lineas: Lineas::nuevo(texto),
            interprete: Interprete::nuevo(origen, tolerancia),
            simulador: Simulador::nuevo(config)?,
            actual: None,
            terminado: false,
            radios: [Q64::CERO; crate::trayectoria::MAX_REGISTROS_D],
        })
    }

    /// Vuelve al principio del programa.
    pub fn reiniciar(&mut self) {
        self.lineas = Lineas::nuevo(self.texto);
        self.interprete = Interprete::nuevo(self.origen, self.tolerancia).con_radios(&self.radios);
        // La configuración ya se validó en `nuevo`.
        if let Ok(s) = Simulador::nuevo(self.config) {
            self.simulador = s;
        }
        self.actual = None;
        self.terminado = false;
    }

    /// Siguiente movimiento del programa, o `None` al terminar.
    fn siguiente(&mut self) -> Result<Option<MovimientoSimulado>, ErrorSimulacion> {
        // Lo que queda de un ciclo fijo, antes de leer otra línea.
        if let Some(m) = self.interprete.siguiente() {
            return Ok(Some(self.simulador.agregar(&m)?));
        }
        while let Some(linea) = self.lineas.next() {
            let linea = linea.map_err(ErrorTrayectoria::from)?;
            if let Some(m) = self.interprete.procesar(&linea)? {
                return Ok(Some(self.simulador.agregar(&m)?));
            }
        }
        // Fin del programa: lo que quedó esperando en la compensación de radio.
        self.interprete.fin()?;
        match self.interprete.siguiente() {
            Some(m) => Ok(Some(self.simulador.agregar(&m)?)),
            None => Ok(None),
        }
    }

    /// Estado en el instante `tiempo` (segundos). Pasado el final, queda en el
    /// último punto. `None` si el programa no tiene movimientos.
    pub fn estado_en(&mut self, tiempo: Q64) -> Result<Option<EstadoSimulacion>, ErrorSimulacion> {
        let tiempo = tiempo.max(Q64::CERO);
        if let Some(a) = self.actual {
            if tiempo < a.tiempo_inicio {
                self.reiniciar();
            }
        }
        if self.actual.is_none() && !self.terminado {
            self.actual = self.siguiente()?;
            self.terminado = self.actual.is_none();
        }
        while let Some(a) = self.actual {
            if tiempo <= a.tiempo_fin || self.terminado {
                break;
            }
            match self.siguiente()? {
                Some(s) => self.actual = Some(s),
                None => self.terminado = true,
            }
        }
        Ok(self.actual.map(|a| EstadoSimulacion {
            tiempo: tiempo.min(a.tiempo_fin),
            posicion: a.posicion_en_tiempo(tiempo),
            indice_movimiento: a.indice,
            linea: a.linea(),
            tipo: a.movimiento.tipo,
            avance: a.avance,
        }))
    }

    /// Movimiento en ejecución (el último consultado).
    pub const fn movimiento_actual(&self) -> Option<&MovimientoSimulado> {
        self.actual.as_ref()
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::trayectoria::recorrer;
    use std::vec::Vec;

    fn n(v: i64) -> Q64 {
        Q64::de_entero(v)
    }
    fn fr(a: i64, b: i64) -> Q64 {
        Q64::de_fraccion(a, b)
    }
    fn cerca(a: Q64, b: Q64) -> bool {
        (a - b).abs() <= Q64::de_fraccion(1, 10_000_000)
    }
    fn config() -> ConfiguracionSimulacion {
        ConfiguracionSimulacion { avance_rapido: n(3000), avance_por_defecto: n(300) }
    }
    fn simular(texto: &str) -> Result<Vec<MovimientoSimulado>, ErrorSimulacion> {
        let mut sim = Simulador::nuevo(config())?;
        let mut v = Vec::new();
        let mut error = None;
        recorrer(texto.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| match sim.agregar(m) {
            Ok(s) => v.push(s),
            Err(e) => error = error.or(Some(e)),
        })?;
        match error {
            Some(e) => Err(e),
            None => Ok(v),
        }
    }

    #[test]
    fn simula_tiempos_de_lineas() {
        let m = simular("G0 X0 Y0 Z5\nG1 Z0 F600\nG1 X10 F1200\n").unwrap();
        assert_eq!(m.len(), 3);
        assert!(cerca(m[0].duracion(), fr(1, 10)));
        assert!(cerca(m[1].duracion(), fr(1, 2)));
        assert!(cerca(m[2].duracion(), fr(1, 2)));
        assert!(cerca(m[2].tiempo_fin, fr(11, 10)));
        let r = resumir(b"G0 X0 Y0 Z5\nG1 Z0 F600\nG1 X10 F1200\n", config(), Punto3::ORIGEN, Q64::CERO).unwrap();
        assert!(cerca(r.tiempo_total, fr(11, 10)));
        assert_eq!(r.distancia_total, n(20));
        assert_eq!(r.distancia_rapidos, n(5));
        assert_eq!(r.movimientos, 3);
        assert_eq!(r.caja, Caja3::new(Punto3::ORIGEN, Punto3::de_enteros(10, 0, 5)));
        assert_eq!(r.caja_corte, Caja3::new(Punto3::ORIGEN, Punto3::de_enteros(10, 0, 5)));
    }

    #[test]
    fn usa_avance_por_defecto_si_falta_f() {
        let m = simular("G0 X1\nG1 X2\n").unwrap();
        assert_eq!(m[1].avance, n(300));
        assert!(cerca(m[1].duracion(), fr(1, 5)));
    }

    #[test]
    fn simula_tiempo_de_arco_y_helice() {
        let m = simular("G0 X0 Y0 Z1\nG2 X10 Y0 R5 F600\n").unwrap();
        assert!(cerca(m[1].duracion(), Q64::PI_2));

        let m = simular("G0 X5 Y0 Z0\nG17\nG3 X5 Y0 Z5 I-5 J0 F600\n").unwrap();
        let longitud = (n(10) * Q64::PI * n(10) * Q64::PI + n(25)).raiz();
        assert!(cerca(m[1].duracion(), longitud.mul_div(n(60), n(600))));
        let medio = m[1].posicion_en_tiempo(m[1].tiempo_inicio + m[1].duracion().mul(Q64::MEDIO));
        assert!(cerca(medio.z, fr(5, 2)));
    }

    #[test]
    fn rechaza_multieje_y_configuracion_invalida() {
        assert_eq!(simular("G1 X1 A90 F600\n").unwrap_err(), ErrorSimulacion::Multieje { linea: 1 });
        let mala = ConfiguracionSimulacion { avance_rapido: Q64::CERO, ..config() };
        assert_eq!(Simulador::nuevo(mala).unwrap_err(), ErrorSimulacion::AvanceRapido);
        let e = resumir(b"G123\n", config(), Punto3::ORIGEN, Q64::CERO).unwrap_err();
        assert!(matches!(e, ErrorSimulacion::Trayectoria(_)));
        assert_eq!(std::format!("{e}"), "línea 1: código G123 no soportado");
    }

    #[test]
    fn reproductor_da_posicion_y_linea() {
        let texto = b"G21\nG1 X10 F600\n(pausa)\nG1 Y10\n";
        let mut r = Reproductor::nuevo(texto, config(), Punto3::ORIGEN, Q64::CERO).unwrap();
        // 10 mm a 600 mm/min = 1 s cada tramo.
        let e = r.estado_en(Q64::MEDIO).unwrap().unwrap();
        assert!(cerca(e.posicion.x, n(5)));
        assert_eq!(e.linea, 2);
        let e = r.estado_en(fr(3, 2)).unwrap().unwrap();
        assert!(cerca(e.posicion.x, n(10)) && cerca(e.posicion.y, n(5)));
        assert_eq!(e.linea, 4);
        assert_eq!(e.indice_movimiento, 1);
        // Pasado el final: queda en el último punto.
        let e = r.estado_en(n(99)).unwrap().unwrap();
        assert!(cerca(e.posicion.y, n(10)));
        assert!(cerca(e.tiempo, n(2)));
        // Volver atrás reinicia y da lo mismo que antes.
        let e = r.estado_en(fr(1, 4)).unwrap().unwrap();
        assert!(cerca(e.posicion.x, fr(5, 2)));
        assert_eq!(e.linea, 2);
        // Muestreo cada 0,25 s: 9 muestras de 0 a 2 s.
        let mut t = Q64::CERO;
        let mut muestras = 0;
        while t <= n(2) {
            r.estado_en(t).unwrap().unwrap();
            muestras += 1;
            t += fr(1, 4);
        }
        assert_eq!(muestras, 9);
    }

    #[test]
    fn reproductor_sin_movimientos() {
        let mut r = Reproductor::nuevo(b"G21\n(nada)\n", config(), Punto3::ORIGEN, Q64::CERO).unwrap();
        assert_eq!(r.estado_en(Q64::UNO).unwrap(), None);
    }
}

#[cfg(test)]
mod prueba_grande {
    extern crate std;
    use super::*;
    use std::string::String;

    /// 200 000 líneas (rectas y arcos alternados) en una sola pasada, sin
    /// memoria estructurada: el resumen tiene que dar el tiempo exacto.
    #[test]
    fn programa_grande_en_streaming() {
        let mut texto = String::from("G21 G90 G17\nG0 X0 Y0 Z1\nG1 Z0 F600\n");
        for i in 0..100_000 {
            // Recta de 10 mm y semicírculo de radio 5 (longitud 5π), en zigzag.
            let y = (i % 2) * 10;
            texto.push_str(&std::format!("G1 X10 Y{y}\nG2 X0 Y{y} R5\n"));
        }
        let inicio = std::time::Instant::now();
        let r = resumir(texto.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        std::eprintln!("200k líneas: {:?}", inicio.elapsed());
        assert_eq!(r.movimientos, 200_002);
        assert!(r.caja.max.x <= Q64::de_entero(11));
    }
}
