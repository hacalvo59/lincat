//! Simulación con material: el bloque como mapa de alturas que el programa va
//! cortando al reproducirlo, con los choques en rojo.
//!
//! No le cree al generador: lee el G-code del editor, como lo leería la
//! máquina. Es choque un rápido que toca material, si el programa salió del
//! diseño un corte adentro de la pieza y, si la herramienta tiene portaherramientas en la
//! biblioteca, el porta que toca material. También la herramienta (o el porta) que se mete en
//! la sujeción (las mordazas de la morsa o las bridas), que se dibuja encima del material.
//! Después de verificar, lo que quedó arriba de la pieza (sin cortar) se ve en azul.
//!
//! El material es un objeto con capas (regla del objeto universal): la 0 es su
//! transformación (la cámara), la 1 su contenido (el material que queda y las
//! marcas) y la 2 su apariencia. El bus solo lleva qué capa cambió; cualquiera
//! repinta, y solo el programa cambia la 1.
//!
//! Todo en Q64 (2026-12-12): las alturas de las celdas, la herramienta, los rayos de la
//! vista. «Cortado de lado a lado» es `Q64::MIN`.

use crate::config::TextoFijo;
use core::fmt::Write;
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Bus;
use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::gcode::{Lineas, Llamadas};
use cam_biblioteca::herramienta::TipoPunta;
use cam_biblioteca::simulacion::{ConfiguracionSimulacion, MovimientoSimulado, Simulador};
use cam_biblioteca::trayectoria::{Interprete, TipoMovimiento, Tramo};
use componentes::vista::Camara;
use motor::q64::{Caja3, Punto3, Punto3 as P3, Q64};
use motor::Rect;
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{dibujar_texto_con, Fuente};

type V3 = [Q64; 3];

const CERO: Q64 = Q64::CERO;
const UNO: Q64 = Q64::UNO;
const MEDIO: Q64 = Q64::MEDIO;
/// Lo que se perdona al medir un choque (mm): el redondeo del G-code y de los arcos.
const TOL: Q64 = Q64::de_fraccion(4, 100);
/// Cuánto puede apartarse una cuerda de su arco (mm).
const FLECHA: Q64 = Q64::de_fraccion(5, 1000);
const CELDA_MINIMA: Q64 = Q64::de_fraccion(1, 4);
/// 1e-4, 1e-6, 1e-7, 1e-9 (mm).
const E4: Q64 = Q64::de_fraccion(1, 10_000);
const E6: Q64 = Q64::de_fraccion(1, 1_000_000);
const E7: Q64 = Q64::de_fraccion(1, 10_000_000);
const E9: Q64 = Q64::de_fraccion(1, 1_000_000_000);
/// Cortado de lado a lado (o, en la pieza, «ahí no hay»).
const NADA: Q64 = Q64::MIN;
const OBJETO: u8 = 0;
const CAPA_TRANSFORMACION: u8 = 0;
const CAPA_CONTENIDO: u8 = 1;
const CAPA_APARIENCIA: u8 = 2;
const MADERA: Rgb = Rgb::new(196, 160, 112);
const CORTADO: Rgb = Rgb::new(226, 198, 154);
const CHOQUE: Rgb = Rgb::new(235, 48, 48);
const HERRAMIENTA: Rgb = Rgb::new(255, 160, 20);
/// Lo que quedó sin cortar (arriba de la pieza), tras verificar.
const SOBRA: Rgb = Rgb::new(70, 130, 220);
/// La sujeción (acero).
const SUJECION: Rgb = Rgb::new(150, 158, 170);
/// Las piezas que puede tener la sujeción.
const MAX_SUJECION: usize = cam_biblioteca::sujecion::MAX_PIEZAS;

fn fr(n: i64, d: i64) -> Q64 {
    Q64::de_fraccion(n, d)
}

fn vector(v: motor::q64::Vector3) -> V3 {
    [v.x, v.y, v.z]
}

fn punto(p: Punto3) -> V3 {
    [p.x, p.y, p.z]
}

/// Las celdas (de `i0` a `i1`, sin ella) que toca un tramo de `lo` a `hi` con `radio` de costado.
fn rango_con(lo: Q64, hi: Q64, origen: Q64, n: usize, radio: Q64, paso: Q64) -> (usize, usize) {
    let i0 = ((lo - radio - origen) / paso).piso().max(0) as usize;
    let i1 = ((hi + radio - origen) / paso + UNO).piso().max(0) as usize;
    (i0, i1.min(n))
}

/// El entero de arriba, para contar pasos (lo negativo da 0).
fn techo(x: Q64) -> usize {
    if x <= CERO { 0 } else { (-((-x).piso())) as usize }
}

#[derive(Copy, Clone, Debug, PartialEq)]
enum Forma {
    Plana,
    Bola,
    /// Cuánto sube por milímetro de radio (cota de la punta cónica).
    Cono(Q64),
    /// Un disco de sierra parado sobre el recorrido: `radio` es el del disco y esto, la mitad de
    /// su espesor (el ancho del corte). En la punta de una recta deja el arco del disco.
    Disco(Q64),
}

#[derive(Copy, Clone, Debug)]
struct Util {
    radio: Q64,
    forma: Forma,
    largo: Q64,
    /// El portaherramientas: radio, voladizo (desde la punta) y largo.
    porta: Option<(Q64, Q64, Q64)>,
}

impl Util {
    fn de(biblioteca: &Biblioteca, t: Option<u32>) -> Option<Util> {
        let f = biblioteca.buscar(t.or(biblioteca.activa)?)?;
        let h = &f.herramienta;
        let porta = f.porta.map(|p| (p.diametro * MEDIO, p.voladizo, p.largo));
        if h.tipo == cam_biblioteca::herramienta::TipoHerramienta::Sierra {
            // El disco: lo que se ve arriba del borde es su radio (y el agregado, si lo hay).
            let largo = f.porta.map_or(h.diametro * MEDIO, |p| p.voladizo);
            return Some(Util { radio: h.diametro * MEDIO, forma: Forma::Disco(h.longitud_corte * MEDIO), largo, porta });
        }
        let forma = match h.tipo_punta {
            TipoPunta::Plana => Forma::Plana,
            TipoPunta::Esferica { .. } => Forma::Bola,
            TipoPunta::Pasante { angulo, .. } => {
                // El ángulo es en grados: la mitad, en radianes.
                let medio = angulo.mul_div(Q64::PI, Q64::de_entero(360));
                let (s, c) = medio.sin_cos();
                if s > CERO { Forma::Cono(c / s) } else { Forma::Plana }
            }
        };
        // Con porta, lo que se ve de la herramienta es su voladizo.
        let largo = f.porta.map_or(Q64::de_entero(25), |p| p.voladizo);
        Some(Util { radio: h.diametro * MEDIO, forma, largo, porta })
    }

    /// Cuánto sube la herramienta a distancia `d` del eje (d² = `d2`).
    fn sube(&self, d2: Q64) -> Q64 {
        match self.forma {
            Forma::Plana | Forma::Disco(_) => CERO,
            Forma::Bola => self.radio - (self.radio * self.radio - d2).raiz(),
            Forma::Cono(k) => k * d2.raiz(),
        }
    }
}

/// Lo que el dibujo del material calcula una vez por cuadro (la dirección de los rayos es la
/// misma en todos los píxeles): así cada píxel multiplica en vez de dividir.
struct Vista {
    /// 1/d de cada coordenada (0 si d es 0: no se usa).
    inv_d: V3,
    /// Cuánto avanza t de una celda a la siguiente en x e y: paso / |d|.
    delta: [Q64; 2],
    inv_paso: Q64,
    inv_2paso: Q64,
    /// 1 / (alto del bloque).
    inv_alto: Q64,
}

impl Vista {
    fn de(m: &SimMaterial, d: V3) -> Self {
        let inv = |x: Q64| if x == CERO { CERO } else { UNO / x };
        let delta = |k: usize| if d[k].abs() >= E9 { m.paso / d[k].abs() } else { Q64::MAX };
        Vista { inv_d: d.map(inv), delta: [delta(0), delta(1)], inv_paso: inv(m.paso), inv_2paso: inv(Q64::de_entero(2) * m.paso), inv_alto: inv(m.caja[5] - m.caja[2]) }
    }
}

/// Un segmento recto del recorrido, visto desde una celda.
struct Pasada {
    largo: Q64,
    za: Q64,
    pendiente: Q64,
    util: Util,
    /// √(1 + pendiente²) (bola) o 1 / (k² − pendiente²) (cono): lo mismo para toda la pasada.
    fijo: Q64,
}

impl Pasada {
    fn nueva(largo: Q64, za: Q64, pendiente: Q64, util: Util) -> Self {
        let fijo = match util.forma {
            Forma::Bola => (UNO + pendiente * pendiente).raiz(),
            Forma::Cono(k) if pendiente.abs() < k => UNO / (k * k - pendiente * pendiente),
            _ => CERO,
        };
        Pasada { largo, za, pendiente, util, fijo }
    }
}

impl Pasada {
    /// Lo más bajo que llega la herramienta sobre un punto que está a `s` a lo
    /// largo del segmento y a `perp2` (al cuadrado) de costado, hasta `radio`.
    fn baja(&self, s: Q64, perp2: Q64, radio: Q64) -> Option<Q64> {
        let h2 = radio * radio - perp2;
        if h2 < CERO {
            return None;
        }
        // El disco: una franja del ancho del corte a lo largo de la recta; más allá de sus
        // puntas, el arco del disco (el borde sube como un círculo de su radio). Quieto (bajando
        // o subiendo), su huella es la del espesor: lo que corta al bajar lo recorre la recta.
        if let Forma::Disco(medio) = self.util.forma {
            if perp2 > medio * medio {
                return None;
            }
            if self.largo <= E9 {
                return (s * s + perp2 <= medio * medio).then_some(self.za);
            }
            let x = s.clamp(CERO, self.largo);
            let fuera = s - x;
            let d2 = fuera * fuera;
            if d2 >= radio * radio {
                return None;
            }
            return Some(self.za + self.pendiente * x + radio - (radio * radio - d2).raiz());
        }
        // Fresa plana y pasada horizontal (lo común): la altura es la de la pasada; solo hay
        // que saber si la celda queda dentro, y eso se compara al cuadrado, sin raíz.
        if matches!(self.util.forma, Forma::Plana) && self.pendiente == CERO {
            let fuera = (s < CERO && s * s > h2) || (s > self.largo && (s - self.largo) * (s - self.largo) > h2);
            return if fuera { None } else { Some(self.za) };
        }
        let w = h2.raiz();
        let (lo, hi) = ((s - w).max(CERO), (s + w).min(self.largo));
        if lo > hi {
            return None;
        }
        let en = |x: Q64| self.za + self.pendiente * x + self.util.sube(perp2 + (x - s) * (x - s));
        let mut m = en(lo).min(en(hi));
        let p = self.pendiente;
        // Donde la derivada se anula, si cae adentro.
        let critico = match self.util.forma {
            Forma::Plana | Forma::Disco(_) => None,
            Forma::Bola => Some(s - p * (self.util.radio * self.util.radio - perp2).raiz() / self.fijo),
            Forma::Cono(k) if p.abs() < k => Some(s - p * (perp2 * self.fijo).raiz()),
            Forma::Cono(_) => None,
        };
        if let Some(x) = critico {
            m = m.min(en(x.clamp(lo, hi)));
        }
        Some(m)
    }
}

/// Hasta dónde se cortó (offsets: no retiene el texto).
#[derive(Copy, Clone)]
struct Avance {
    pos: usize,
    numero: u32,
    /// Los subprogramas (M98) que quedaron abiertos.
    llamadas: Llamadas,
    interprete: Interprete,
    simulador: Simulador,
    actual: Option<MovimientoSimulado>,
    /// Fracción ya cortada del movimiento en curso.
    hecho: Q64,
    choca: bool,
    /// El porta del movimiento en curso ya tocó (se cuenta una vez por movimiento).
    choca_porta: bool,
    /// El movimiento en curso ya se metió en la sujeción (ídem).
    choca_sujecion: bool,
    util: Option<Util>,
    pedida: Option<u32>,
    tiempo_ms: u64,
    terminado: bool,
    /// El movimiento en curso es el primero: sale de una posición supuesta (el cero de pieza),
    /// no de donde está la herramienta de verdad.
    primero: bool,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Choques {
    /// Movimientos en rápido que tocan material.
    pub rapidos: u32,
    /// Movimientos que cortan adentro de la pieza.
    pub mordidas: u32,
    /// Movimientos en que el portaherramientas toca material.
    pub porta: u32,
    /// Movimientos en que la herramienta (o el porta) se mete en la sujeción.
    pub sujecion: u32,
    /// Línea del programa del primero.
    pub primera_linea: Option<u32>,
}

impl Choques {
    pub fn total(&self) -> u32 {
        self.rapidos + self.mordidas + self.porta + self.sujecion
    }
}

pub struct SimMaterial<'a> {
    celdas: &'a mut [Q64],
    pieza: &'a mut [Q64],
    marcas: &'a mut [Q64],
    imagen: &'a mut [u32],
    caja: [Q64; 6],
    paso: Q64,
    nx: usize,
    ny: usize,
    /// Las medidas no las dio el proceso: salen del recorrido.
    supuesto: bool,
    hay_pieza: bool,
    avance: Option<Avance>,
    sin_herramienta: bool,
    choques: Choques,
    /// Pinta en azul lo que quedó arriba de la pieza (tras verificar).
    ver_sobrante: bool,
    cambios: Bus,
    perdidos: u32,
    camara: Camara,
    area: Rect,
    fondo: Rgb,
    grueso: bool,
    /// Tabla de radios de compensación (D0, D1, …) para G41/G42.
    radios: [Q64; cam_biblioteca::trayectoria::MAX_REGISTROS_D],
    /// La vuelta de ejes del programa: un canto escrito de costado se simula con la cara arriba
    /// (el material se mira desde arriba).
    ejes: Option<cam_biblioteca::gcode::Ejes>,
    /// Las piezas de la sujeción (en las coordenadas del programa).
    sujecion: [Option<Caja3>; MAX_SUJECION],
}

impl<'a> SimMaterial<'a> {
    /// La tabla de radios de compensación; si cambia, la simulación vuelve a empezar.
    pub fn fijar_radios(&mut self, radios: &[Q64]) {
        let mut nueva = [CERO; cam_biblioteca::trayectoria::MAX_REGISTROS_D];
        for (d, &r) in radios.iter().enumerate().take(nueva.len()) {
            nueva[d] = r;
        }
        if nueva != self.radios {
            self.radios = nueva;
            self.avance = None;
        }
    }

    /// La vuelta de ejes del programa (`None`: tal cual); si cambia, la simulación vuelve a
    /// empezar.
    pub fn fijar_ejes(&mut self, ejes: Option<cam_biblioteca::gcode::Ejes>) {
        if ejes != self.ejes {
            self.ejes = ejes;
            self.avance = None;
        }
    }

    /// `memoria`: tres números por celda. `imagen`: ancho×alto de la pantalla.
    pub fn nueva(memoria: &'a mut [Q64], imagen: &'a mut [u32]) -> Self {
        let n = memoria.len() / 3;
        let (celdas, otros) = memoria.split_at_mut(n);
        let (pieza, marcas) = otros.split_at_mut(n);
        Self {
            celdas,
            pieza,
            marcas,
            imagen,
            caja: [CERO; 6],
            paso: CELDA_MINIMA,
            nx: 0,
            ny: 0,
            supuesto: false,
            hay_pieza: false,
            avance: None,
            sin_herramienta: false,
            choques: Choques::default(),
            ver_sobrante: false,
            cambios: Bus::nuevo(),
            perdidos: 0,
            camara: Camara::default(),
            area: Rect::new(0, 0, 0, 0),
            fondo: Rgb::new(0, 0, 0),
            grueso: false,
            radios: [CERO; cam_biblioteca::trayectoria::MAX_REGISTROS_D],
            ejes: None,
            sujecion: [None; MAX_SUJECION],
        }
    }

    /// Las piezas de la sujeción (a lo sumo [`MAX_SUJECION`]); si cambian, la simulación vuelve
    /// a empezar.
    pub fn fijar_sujecion(&mut self, piezas: &[Caja3]) {
        let nueva: [Option<Caja3>; MAX_SUJECION] = core::array::from_fn(|i| piezas.get(i).copied());
        if nueva != self.sujecion {
            self.sujecion = nueva;
            self.reiniciar();
        }
    }

    pub fn sujecion(&self) -> impl Iterator<Item = Caja3> + '_ {
        self.sujecion.iter().flatten().copied()
    }

    pub fn choques(&self) -> Choques {
        self.choques
    }

    pub fn compara_con_pieza(&self) -> bool {
        self.hay_pieza
    }

    pub fn tiene_bloque(&self) -> bool {
        self.nx > 0
    }

    /// El bloque del programa. Olvida la pieza.
    pub fn fijar_bloque(&mut self, caja: Option<Caja3>, supuesto: bool) {
        self.hay_pieza = false;
        self.supuesto = supuesto;
        (self.nx, self.ny) = (0, 0);
        if let Some(c) = caja {
            let (a, b) = (punto(c.min), punto(c.max));
            let (w, h) = (b[0] - a[0], b[1] - a[1]);
            if w > CERO && h > CERO && b[2] > a[2] && !self.celdas.is_empty() {
                let cabe = self.celdas.len();
                let mut paso = CELDA_MINIMA;
                while (techo(w / paso) + 1) * (techo(h / paso) + 1) > cabe {
                    paso = paso * fr(11, 10);
                }
                (self.nx, self.ny) = (techo(w / paso).max(1), techo(h / paso).max(1));
                self.paso = paso;
                self.caja = [a[0], a[1], a[2], b[0], b[1], b[2]];
            }
        }
        self.reiniciar();
    }

    /// La pieza exacta que tiene que quedar: `altura(x, y)` en coordenadas de
    /// máquina (`None` = ahí no hay pieza).
    pub fn fijar_pieza(&mut self, altura: impl Fn(Q64, Q64) -> Option<Q64>) {
        for j in 0..self.ny {
            for i in 0..self.nx {
                let (x, y) = self.centro(i, j);
                self.pieza[j * self.nx + i] = altura(x, y).unwrap_or(NADA);
            }
        }
        self.hay_pieza = self.nx > 0;
    }

    /// El centro de la celda: origen + paso·(k + ½) (crudo exacto: paso·(2k + 1) / 2).
    fn centro(&self, i: usize, j: usize) -> (Q64, Q64) {
        let en = |o: Q64, k: usize| o + Q64(self.paso.0 * (2 * k as i128 + 1) >> 1);
        (en(self.caja[0], i), en(self.caja[1], j))
    }

    /// El bloque entero otra vez.
    pub fn reiniciar(&mut self) {
        let n = self.nx * self.ny;
        self.celdas[..n].fill(self.caja[5]);
        self.marcas[..n].fill(CERO);
        self.avance = None;
        self.choques = Choques::default();
        self.sin_herramienta = false;
        self.ver_sobrante = false;
        let _ = self.cambios.publicar_cambio_capa(OBJETO, CAPA_CONTENIDO); // Lleno: el bus lo cuenta en perdidos() y atender() repinta todo.
    }

    /// Deja el material como está a los `ms` del programa. Hacia adelante solo
    /// corta lo nuevo; hacia atrás arranca del bloque entero.
    pub fn llevar_a(&mut self, texto: &[u8], config: ConfiguracionSimulacion, biblioteca: &Biblioteca, ms: u64, total_ms: u64) {
        if self.nx == 0 {
            return;
        }
        if self.avance.is_some_and(|a| ms < a.tiempo_ms) {
            self.reiniciar();
        }
        let mut av = match self.avance {
            Some(a) => a,
            None => {
                let Ok(simulador) = Simulador::nuevo(config) else { return };
                Avance {
                    pos: 0,
                    numero: 0,
                    llamadas: Llamadas::NINGUNA,
                    interprete: Interprete::nuevo(P3::ORIGEN, CERO).con_radios(&self.radios).con_ejes(self.ejes),
                    simulador,
                    actual: None,
                    hecho: CERO,
                    choca: false,
                    choca_porta: false,
                    choca_sujecion: false,
                    util: Util::de(biblioteca, None),
                    pedida: None,
                    tiempo_ms: 0,
                    terminado: false,
                    primero: false,
                }
            }
        };
        if ms == av.tiempo_ms && (ms > 0 || self.avance.is_some()) {
            return;
        }
        av.tiempo_ms = ms;
        if ms == 0 {
            self.avance = Some(av);
            return;
        }
        // `None`: hasta el final.
        let hasta = (ms < total_ms).then(|| Q64::de_fraccion(ms.min(i64::MAX as u64) as i64, 1000));
        let mut cambio = false;
        let mut lineas = Lineas::desde_con(texto, av.pos, av.numero, av.llamadas);
        loop {
            if let Some(m) = av.actual {
                let (ini, fin) = (m.tiempo_inicio, m.tiempo_fin);
                let t = match hasta {
                    Some(h) if h < fin && fin > ini => ((h - ini) / (fin - ini)).max(CERO),
                    _ => UNO,
                };
                if t > av.hecho {
                    // El primer rápido sale del punto supuesto (el cero de pieza, que con
                    // sobreespesor queda dentro del material): la máquina arranca donde esté,
                    // así que ni corta ni choca.
                    let supuesto = av.primero && m.movimiento.tipo == TipoMovimiento::Rapido;
                    if !supuesto {
                        cambio |= self.cortar(&m, av.hecho, t, &mut av);
                    }
                    av.hecho = t;
                }
                if hasta.is_some_and(|h| h < fin) {
                    break;
                }
            }
            if av.terminado {
                break;
            }
            // Lo que queda de un ciclo fijo, antes de leer otra línea.
            let mut siguiente = av.interprete.siguiente().and_then(|m| av.simulador.agregar(&m).ok());
            if siguiente.is_none() {
                for l in lineas.by_ref() {
                    let Ok(l) = l else { break };
                    if let Some(t) = l.valor(b'T') {
                        av.pedida = u32::try_from(t.piso()).ok();
                    }
                    if l.codigos(b'M').any(|m| m == Q64::de_entero(6)) {
                        av.util = Util::de(biblioteca, av.pedida);
                    }
                    match av.interprete.procesar(&l) {
                        Ok(Some(m)) => {
                            siguiente = av.simulador.agregar(&m).ok();
                            break;
                        }
                        Ok(None) => {}
                        Err(_) => break,
                    }
                }
            }
            // Fin del programa: lo que quedó esperando en la compensación de radio.
            if siguiente.is_none() && av.interprete.fin().is_ok() {
                siguiente = av.interprete.siguiente().and_then(|m| av.simulador.agregar(&m).ok());
            }
            match siguiente {
                Some(m) => {
                    av.primero = av.actual.is_none();
                    av.actual = Some(m);
                    av.hecho = CERO;
                    av.choca = false;
                    av.choca_porta = false;
                    av.choca_sujecion = false;
                }
                None => {
                    av.terminado = true;
                    break;
                }
            }
        }
        av.pos = lineas.posicion();
        av.numero = lineas.numero();
        av.llamadas = lineas.llamadas();
        self.avance = Some(av);
        if cambio {
            let _ = self.cambios.publicar_cambio_capa(OBJETO, CAPA_CONTENIDO); // Lleno: el bus lo cuenta en perdidos() y atender() repinta todo.
        }
    }

    /// Corta la parte `t0..t1` de un movimiento. ¿Cambió el material?
    fn cortar(&mut self, m: &MovimientoSimulado, t0: Q64, t1: Q64, av: &mut Avance) -> bool {
        let tramo = &m.movimiento.tramo;
        let caja = tramo.caja();
        let arriba = caja.min.z >= self.caja[5];
        // La sujeción puede estar arriba del bloque (las bridas): se mira aunque no corte.
        let con_sujecion = self.sujecion().any(|c| caja.min.z < c.max.z);
        if arriba && !con_sujecion {
            return false;
        }
        let Some(util) = av.util else {
            self.sin_herramienta |= !arriba;
            return false;
        };
        let rapido = m.movimiento.tipo == TipoMovimiento::Rapido;
        let n = match tramo {
            Tramo::Linea { .. } => 1,
            Tramo::Arco(a) => {
                let r = a.radio.max(FLECHA);
                let angulo = (Q64::de_entero(8) * FLECHA / r).raiz().min(fr(3, 10));
                techo(a.barrido.abs() * (t1 - t0) / angulo).clamp(1, 4096)
            }
        };
        let en = |t: Q64| punto(tramo.evaluar(t));
        let mut a = en(t0);
        let (mut cambio, mut choca, mut porta, mut sujecion) = (false, false, false, false);
        for k in 1..=n {
            let b = en(t0 + (t1 - t0).mul_div(Q64::de_entero(k as i64), Q64::de_entero(n as i64)));
            if !arriba {
                let (c, x, pt) = self.recta(a, b, util, rapido);
                cambio |= c;
                choca |= x;
                porta |= pt;
            }
            sujecion |= con_sujecion && !sujecion && self.toca_sujecion(a, b, util);
            a = b;
        }
        if sujecion && !av.choca_sujecion {
            av.choca_sujecion = true;
            self.choques.sujecion += 1;
            self.choques.primera_linea.get_or_insert(m.linea());
        }
        if porta && !av.choca_porta {
            av.choca_porta = true;
            self.choques.porta += 1;
            self.choques.primera_linea.get_or_insert(m.linea());
        }
        if choca && !av.choca {
            av.choca = true;
            if rapido {
                self.choques.rapidos += 1;
            } else {
                self.choques.mordidas += 1;
            }
            self.choques.primera_linea.get_or_insert(m.linea());
        }
        cambio || choca || porta || sujecion
    }

    /// ¿La herramienta de `a` a `b` se mete en la sujeción? La parte de radio entero arranca
    /// donde termina la punta (una bola, una V); abajo, el eje solo. El porta, desde su voladizo.
    fn toca_sujecion(&self, a: V3, b: V3, util: Util) -> bool {
        use cam_biblioteca::sujecion::recorrido_toca;
        let alto_punta = match util.forma {
            Forma::Plana | Forma::Disco(_) => CERO,
            Forma::Bola => util.radio,
            Forma::Cono(k) => k * util.radio,
        };
        let subir = |p: V3, dz: Q64| [p[0], p[1], p[2] + dz];
        self.sujecion().any(|c| {
            recorrido_toca(&c, subir(a, alto_punta), subir(b, alto_punta), util.radio, TOL)
                || (alto_punta > CERO && recorrido_toca(&c, a, b, TOL, TOL))
                || util.porta.is_some_and(|(rp, voladizo, _)| recorrido_toca(&c, subir(a, voladizo), subir(b, voladizo), rp, TOL))
        })
    }

    /// Barre la herramienta de `a` a `b`. Devuelve (cortó, chocó, tocó el porta).
    fn recta(&mut self, a: V3, b: V3, util: Util, rapido: bool) -> (bool, bool, bool) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let total = (dx * dx + dy * dy).raiz();
        // En pedazos, para que el rectángulo de celdas de una diagonal no sea enorme.
        let largo_pedazo = (Q64::de_entero(4) * util.radio).max(Q64::de_entero(8) * self.paso);
        let n = techo(total / largo_pedazo).clamp(1, 1 << 16);
        let (mut cambio, mut choca, mut toca_porta) = (false, false, false);
        let radio_adentro = (util.radio - TOL).max(CERO);
        let parte = |k: usize| Q64::de_fraccion(k as i64, n as i64);
        for k in 0..n {
            let (t0, t1) = (parte(k), parte(k + 1));
            let za = a[2] + (b[2] - a[2]) * t0;
            let zb = a[2] + (b[2] - a[2]) * t1;
            if za.min(zb) >= self.caja[5] {
                continue;
            }
            let (ax, ay) = (a[0] + dx * t0, a[1] + dy * t0);
            let largo = total * (t1 - t0);
            let (ux, uy) = if largo > E9 { (dx / total, dy / total) } else { (UNO, CERO) };
            let (bx, by) = (ax + dx * (t1 - t0), ay + dy * (t1 - t0));
            // Vertical: de un golpe hasta lo más bajo.
            let pasada = if largo > E9 {
                Pasada::nueva(largo, za, (zb - za) / largo, util)
            } else {
                Pasada::nueva(CERO, za.min(zb), CERO, util)
            };
            let rango = |lo: Q64, hi: Q64, origen: Q64, n: usize| {
                let i0 = ((lo - util.radio - origen) / self.paso).piso().max(0) as usize;
                let i1 = ((hi + util.radio - origen) / self.paso + UNO).piso().max(0) as usize;
                (i0, i1.min(n))
            };
            let (i0, i1) = rango(ax.min(bx), ax.max(bx), self.caja[0], self.nx);
            let (j0, j1) = rango(ay.min(by), ay.max(by), self.caja[1], self.ny);
            for j in j0..j1 {
                for i in i0..i1 {
                    let (x, y) = self.centro(i, j);
                    let (px, py) = (x - ax, y - ay);
                    let s = px * ux + py * uy;
                    let perp = px * uy - py * ux;
                    let Some(z) = pasada.baja(s, perp * perp, util.radio) else { continue };
                    let c = j * self.nx + i;
                    let queda = self.celdas[c];
                    let toca = z < queda;
                    let puede_morder = !rapido && self.hay_pieza && self.pieza[c] > z + TOL;
                    if (rapido && toca && queda - z > TOL) || puede_morder {
                        if let Some(adentro) = pasada.baja(s, perp * perp, radio_adentro) {
                            let mal = if rapido { queda - adentro > TOL } else { self.pieza[c] - adentro > TOL };
                            if mal {
                                choca = true;
                                self.marcas[c] = UNO;
                            }
                        }
                    }
                    if toca {
                        self.celdas[c] = if z <= self.caja[2] { NADA } else { z };
                        cambio = true;
                    }
                }
            }
            // El porta: un cilindro desde la punta + el voladizo hacia arriba. Toca si el
            // material de alguna celda bajo él (ya cortado por la herramienta) llega más arriba.
            if let Some((rp, voladizo, _)) = util.porta {
                let (i0, i1) = rango_con(ax.min(bx), ax.max(bx), self.caja[0], self.nx, rp, self.paso);
                let (j0, j1) = rango_con(ay.min(by), ay.max(by), self.caja[1], self.ny, rp, self.paso);
                for j in j0..j1 {
                    for i in i0..i1 {
                        let (x, y) = self.centro(i, j);
                        let (px, py) = (x - ax, y - ay);
                        let s = (px * ux + py * uy).clamp(CERO, largo);
                        let (qx, qy) = (px - ux * s, py - uy * s);
                        if qx * qx + qy * qy > rp * rp {
                            continue;
                        }
                        let z_punta = if largo > E9 { za + (zb - za) * (s / largo) } else { za.min(zb) };
                        let c = j * self.nx + i;
                        let queda = self.celdas[c];
                        if queda != NADA && queda > z_punta + voladizo + TOL {
                            toca_porta = true;
                            self.marcas[c] = UNO;
                        }
                    }
                }
            }
        }
        (cambio, choca, toca_porta)
    }

    /// Lo que quedó arriba de la pieza (sin cortar): área y lo más alto. `None` si no hay pieza
    /// con qué comparar. Cuenta solo donde la pieza tiene material: el resto del bloque fuera de
    /// su contorno (el retazo) no es «sin cortar».
    pub fn sobrante(&self) -> Option<crate::informe::Sobrante> {
        if !self.hay_pieza || self.nx == 0 {
            return None;
        }
        let mut s = crate::informe::Sobrante::default();
        let celda = self.paso * self.paso;
        for c in 0..self.nx * self.ny {
            let (queda, pieza) = (self.celdas[c], self.pieza[c]);
            if pieza != NADA && queda != NADA && queda > pieza + TOL {
                s.area += celda;
                s.alto = s.alto.max(queda - pieza);
            }
        }
        Some(s)
    }

    /// Pinta (o no) en azul lo que quedó sin cortar.
    pub fn mostrar_sobrante(&mut self, si: bool) {
        if si != self.ver_sobrante {
            self.ver_sobrante = si;
            let _ = self.cambios.publicar_cambio_capa(OBJETO, CAPA_CONTENIDO); // Lleno: el bus lo cuenta en perdidos() y atender() repinta todo.
        }
    }

    /// Alto del material en un punto (`Q64::MIN` = cortado de lado a lado; `None` = fuera del bloque).
    pub fn altura_q(&self, x: Q64, y: Q64) -> Option<Q64> {
        let (du, dv) = (x - self.caja[0], y - self.caja[1]);
        if self.nx == 0 || du < CERO || dv < CERO {
            return None;
        }
        let (u, v) = ((du / self.paso).piso() as usize, (dv / self.paso).piso() as usize);
        (u < self.nx && v < self.ny).then(|| self.celdas[v * self.nx + u])
    }

    /// Como [`Self::altura_q`], en mm decimales (para las pruebas; −∞ = cortado de lado a lado).
    #[cfg(test)]
    pub fn altura(&self, x: f64, y: f64) -> Option<f64> {
        let q = |v: f64| Q64((v * 18_446_744_073_709_551_616.0) as i128);
        self.altura_q(q(x), q(y)).map(|z| if z == NADA { f64::NEG_INFINITY } else { z.0 as f64 / 18_446_744_073_709_551_616.0 })
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    /// Publica qué capa del objeto cambió y dice si hay que repintar.
    fn atender(&mut self, camara: &Camara, area: Rect, fondo: Rgb, grueso: bool) -> bool {
        if *camara != self.camara || area.w != self.area.w || area.h != self.area.h || grueso != self.grueso {
            let _ = self.cambios.publicar_cambio_capa(OBJETO, CAPA_TRANSFORMACION); // Lleno: el bus lo cuenta en perdidos() y atender() repinta todo.
        }
        if (fondo.r, fondo.g, fondo.b) != (self.fondo.r, self.fondo.g, self.fondo.b) {
            let _ = self.cambios.publicar_cambio_capa(OBJETO, CAPA_APARIENCIA); // Lleno: el bus lo cuenta en perdidos() y atender() repinta todo.
        }
        (self.camara, self.area, self.fondo, self.grueso) = (*camara, area, fondo, grueso);
        let mut pintar = false;
        while let Some(e) = self.cambios.recibir_registro() {
            pintar |= e.es_cambio_capa();
        }
        if self.cambios.perdidos() != self.perdidos {
            self.perdidos = self.cambios.perdidos();
            pintar = true;
        }
        pintar
    }

    /// Dibuja el material en `area`. `grueso`: a media resolución (mientras se reproduce).
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, camara: &Camara, herramienta: Option<Punto3>, grueso: bool) {
        if (area.w as usize) * (area.h as usize) > self.imagen.len() || area.w == 0 || area.h == 0 {
            return;
        }
        // SAFETY: la imagen tiene al menos w×h u32 (recién comprobado).
        let capa = unsafe { s.mismo_formato(self.imagen.as_mut_ptr(), area.w, area.h, area.w) };
        if self.atender(camara, area, p.vista, grueso) {
            self.pintar(&capa, camara, p.vista, if grueso { 2 } else { 1 });
        }
        let sv = s.con_recorte(area);
        sv.blit(area.x, area.y, &capa);

        let (r, u, _) = camara.ejes();
        let (r, u) = (vector(r), vector(u));
        let (objetivo, escala) = (punto(camara.objetivo), camara.escala);
        let centro = area.centro();
        let tope = Q64::de_entero(10_000);
        let proyectar = |q: V3| {
            let v = [q[0] - objetivo[0], q[1] - objetivo[1], q[2] - objetivo[2]];
            let x = Q64::de_entero(centro.x as i64) + (v[0] * r[0] + v[1] * r[1] + v[2] * r[2]) * escala;
            let y = Q64::de_entero(centro.y as i64) - (v[0] * u[0] + v[1] * u[1] + v[2] * u[2]) * escala;
            (x.clamp(-tope, tope).piso() as i32, y.clamp(-tope, tope).piso() as i32)
        };
        // La sujeción: sus aristas, en rojo si algo se metió.
        let color_sujecion = if self.choques.sujecion > 0 { CHOQUE } else { SUJECION };
        for m in self.sujecion() {
            let esquina = |i: u8| proyectar([if i & 1 == 0 { m.min.x } else { m.max.x }, if i & 2 == 0 { m.min.y } else { m.max.y }, if i & 4 == 0 { m.min.z } else { m.max.z }]);
            for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
                let (a, b) = (esquina(a), esquina(b));
                sv.draw_line(a.0, a.1, b.0, b.1, color_sujecion);
            }
            // La cara de arriba, cruzada: se distingue de las aristas del bloque.
            let (a, b, c, d) = (esquina(4), esquina(7), esquina(5), esquina(6));
            sv.draw_line(a.0, a.1, b.0, b.1, color_sujecion);
            sv.draw_line(c.0, c.1, d.0, d.1, color_sujecion);
        }
        if let Some(pos) = herramienta {
            let q = punto(pos);
            let util = self.avance.and_then(|a| a.util).unwrap_or(Util { radio: UNO, forma: Forma::Plana, largo: Q64::de_entero(25), porta: None });
            let choca = self.avance.is_some_and(|a| a.choca || a.choca_porta || a.choca_sujecion);
            let color = if choca { CHOQUE } else { HERRAMIENTA };
            let (dx, dy) = (r[0] * util.radio, r[1] * util.radio);
            let alto_punta = match util.forma {
                Forma::Plana => CERO,
                Forma::Bola | Forma::Disco(_) => util.radio,
                Forma::Cono(k) => k * util.radio,
            };
            let (z0, z1) = (q[2] + alto_punta, q[2] + alto_punta + util.largo);
            let pts = [proyectar([q[0] - dx, q[1] - dy, z1]), proyectar([q[0] - dx, q[1] - dy, z0]), proyectar(q), proyectar([q[0] + dx, q[1] + dy, z0]), proyectar([q[0] + dx, q[1] + dy, z1])];
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                sv.draw_line(a.0, a.1, b.0, b.1, color);
            }
            sv.fill_circle(pts[2].0, pts[2].1, if choca { 6 } else { 3 }, color);
            // El porta, arriba del voladizo.
            if let Some((rp, voladizo, largo)) = util.porta {
                let (ex, ey) = (r[0] * rp, r[1] * rp);
                let (z0, z1) = (q[2] + voladizo, q[2] + voladizo + largo);
                let caja = [proyectar([q[0] - ex, q[1] - ey, z0]), proyectar([q[0] + ex, q[1] + ey, z0]), proyectar([q[0] + ex, q[1] + ey, z1]), proyectar([q[0] - ex, q[1] - ey, z1])];
                for i in 0..caja.len() {
                    let (a, b) = (caja[i], caja[(i + 1) % caja.len()]);
                    sv.draw_line(a.0, a.1, b.0, b.1, color);
                }
            }
        }
        self.dibujar_cartel(&sv, p, area);
    }

    fn dibujar_cartel(&self, s: &Surface, p: &Paleta, area: Rect) {
        let (x, y) = (area.x + 12, area.bottom() as i32 - 48);
        if self.nx == 0 {
            dibujar_texto_con(s, x, y, "No hay material que mostrar: generá o abrí un programa.", &Fuente::PEQUENA, p.texto_tenue);
            return;
        }
        let c = self.choques;
        let mut t: TextoFijo<160> = TextoFijo::vacio();
        match (c.primera_linea, self.avance.filter(|a| a.tiempo_ms > 0)) {
            (Some(l), _) => {
                let _ = write!(t, "CHOQUES: {} rápidos por el material, {} cortes en la pieza", c.rapidos, c.mordidas);
                if c.porta > 0 {
                    let _ = write!(t, ", {} del porta", c.porta);
                }
                if c.sujecion > 0 {
                    let _ = write!(t, ", {} en la sujeción", c.sujecion);
                }
                let _ = write!(t, ". El primero, línea {l}.");
            }
            (None, Some(a)) if a.terminado => t.agregar("Programa completo: sin choques."),
            (None, Some(_)) => t.agregar("Sin choques hasta acá."),
            (None, None) => t.agregar("F5 simula; Verificar revisa el programa entero."),
        }
        dibujar_texto_con(s, x, y, t.como_str(), &Fuente::NEGRITA, if c.total() > 0 { CHOQUE } else { p.texto });
        let nota = if self.sin_herramienta {
            "OJO: el programa usa una herramienta que no está en la biblioteca; eso no se simuló."
        } else if self.supuesto {
            "Material supuesto (Z0 arriba, del ancho del recorrido): solo se revisan los rápidos."
        } else if !self.hay_pieza {
            "Sin pieza con qué comparar: solo se revisan los rápidos."
        } else {
            "Se revisan rápidos y cortes contra la pieza, y el porta si la herramienta lo tiene. Azul: sin cortar."
        };
        dibujar_texto_con(s, x, y + 22, nota, &Fuente::PEQUENA, if self.sin_herramienta { CHOQUE } else { p.texto_tenue });
    }

    /// Un rayo por píxel contra el mapa de alturas.
    fn pintar(&self, capa: &Surface, camara: &Camara, fondo: Rgb, salto: u32) {
        capa.clear(fondo);
        if self.nx == 0 {
            return;
        }
        let (r, u, hacia) = camara.ejes();
        let (r, u, hacia) = (vector(r), vector(u), vector(hacia));
        let (objetivo, escala) = (punto(camara.objetivo), camara.escala);
        if escala <= CERO {
            return;
        }
        let d = [-hacia[0], -hacia[1], -hacia[2]];
        let (w, h) = (capa.width(), capa.bounds().h);
        // Como la vista de líneas: el centro del área es el objetivo de la cámara.
        let centro = Rect::new(0, 0, w, h).centro();
        let lejos = Q64::de_entero(100_000);
        let inv_escala = UNO / escala;
        let vista = Vista::de(self, d);
        let mut py = 0;
        while py < h {
            let dy = Q64::de_entero(centro.y as i64 - py as i64) * inv_escala;
            let mut px = 0;
            while px < w {
                let dx = Q64::de_entero(px as i64 - centro.x as i64) * inv_escala;
                let o: V3 = core::array::from_fn(|k| objetivo[k] + r[k] * dx + u[k] * dy + hacia[k] * lejos);
                if let Some(color) = self.rayo(o, d, fondo, &vista) {
                    if salto == 1 {
                        capa.set_pixel(px as i32, py as i32, color);
                    } else {
                        capa.fill_rect(Rect::new(px as i32, py as i32, salto, salto), color);
                    }
                }
                px += salto;
            }
            py += salto;
        }
    }

    fn rayo(&self, o: V3, d: V3, fondo: Rgb, v: &Vista) -> Option<Rgb> {
        let max = [self.caja[0] + Q64(self.paso.0 * self.nx as i128), self.caja[1] + Q64(self.paso.0 * self.ny as i128), self.caja[5]];
        let (mut t0, mut t1, mut cara) = (Q64::MIN, Q64::MAX, 2usize);
        for k in 0..3 {
            if d[k].abs() < E9 {
                if o[k] < self.caja[k] || o[k] > max[k] {
                    return None;
                }
                continue;
            }
            let (a, b) = ((self.caja[k] - o[k]) * v.inv_d[k], (max[k] - o[k]) * v.inv_d[k]);
            if a.min(b) > t0 {
                t0 = a.min(b);
                cara = k;
            }
            t1 = t1.min(a.max(b));
        }
        if t0 >= t1 {
            return None;
        }
        // Recorre las celdas que cruza el rayo dentro del bloque.
        let mut celda = [0isize; 2];
        let (mut proximo, mut delta, mut sentido) = ([Q64::MAX; 2], [Q64::MAX; 2], [0isize; 2]);
        let n = [self.nx as isize, self.ny as isize];
        for k in 0..2 {
            let en = (o[k] + d[k] * (t0 + E6) - self.caja[k]) * v.inv_paso;
            celda[k] = (en.piso() as isize).clamp(0, n[k] - 1);
            if d[k].abs() >= E9 {
                sentido[k] = if d[k] > CERO { 1 } else { -1 };
                let borde = celda[k] + (d[k] > CERO) as isize;
                proximo[k] = (self.caja[k] + Q64(self.paso.0 * borde as i128) - o[k]) * v.inv_d[k];
                delta[k] = v.delta[k];
            }
        }
        let mut t = t0;
        loop {
            let k = if proximo[0] <= proximo[1] { 0 } else { 1 };
            let sale = proximo[k].min(t1);
            let c = celda[1] as usize * self.nx + celda[0] as usize;
            let alto = self.celdas[c];
            if alto > self.caja[2] {
                let z = o[2] + d[2] * t;
                if z <= alto + E7 {
                    // Pared (o la cara de abajo, o la de arriba justo al entrar).
                    let arriba = cara == 2 && d[2] < CERO;
                    let luz = if arriba { self.luz_arriba(celda, v) } else { [fr(62, 100), fr(78, 100), fr(45, 100)][cara] };
                    return Some(self.color(c, alto, luz, fondo, v));
                }
                if o[2] + d[2] * sale <= alto {
                    return Some(self.color(c, alto, self.luz_arriba(celda, v), fondo, v));
                }
            }
            if sale >= t1 {
                return None;
            }
            t = sale;
            cara = k;
            celda[k] += sentido[k];
            if celda[k] < 0 || celda[k] >= n[k] {
                return None;
            }
            proximo[k] += delta[k];
        }
    }

    /// Luz de una tapa: por la pendiente con las vecinas (sin las paredes).
    fn luz_arriba(&self, celda: [isize; 2], v: &Vista) -> Q64 {
        let (i, j) = (celda[0] as usize, celda[1] as usize);
        let z = |i: usize, j: usize| self.celdas[j * self.nx + i];
        let aca = z(i, j);
        let cerca = self.paso * fr(3, 2);
        let baja = |otra: Q64| if (otra - aca).abs() < cerca { otra - aca } else { CERO };
        let gx = if i + 1 < self.nx { baja(z(i + 1, j)) } else { CERO } - if i > 0 { baja(z(i - 1, j)) } else { CERO };
        let gy = if j + 1 < self.ny { baja(z(i, j + 1)) } else { CERO } - if j > 0 { baja(z(i, j - 1)) } else { CERO };
        (UNO + (fr(1, 5) * gx - fr(3, 10) * gy) * v.inv_2paso).clamp(fr(3, 5), fr(11, 10))
    }

    fn color(&self, c: usize, alto: Q64, luz: Q64, fondo: Rgb, v: &Vista) -> Rgb {
        let base = if self.marcas[c] > CERO {
            CHOQUE
        } else if self.ver_sobrante && self.pieza[c] != NADA && alto > self.pieza[c] + TOL {
            SOBRA
        } else if alto >= self.caja[5] - E4 {
            MADERA
        } else {
            // Lo cortado, más claro; más hondo, un poco más apagado.
            let hondo = ((self.caja[5] - alto) * v.inv_alto).clamp(CERO, UNO);
            mezclar(fondo, CORTADO, (hondo * Q64::de_entero(70)).piso() as _)
        };
        let l = |v: u8| (Q64::de_entero(v as i64) * luz).min(Q64::de_entero(255)).piso().max(0) as u8;
        Rgb::new(l(base.r), l(base.g), l(base.b))
    }
}
