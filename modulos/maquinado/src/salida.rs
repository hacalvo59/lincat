//! **La salida a la máquina:** los pasos que entrega el tensor, escritos en código G. La forma es la
//! del sketch (la vuelta va exacta, con la compensación del radio a cargo del control: G41 y el
//! registro D de la herramienta); los bits ya decidieron dónde. Los milímetros salen del Q64 y se
//! escriben al final. La F va a la vista en cada movimiento de corte: es una media de partida que el
//! operario ajusta en su máquina. El texto se escribe en lo que da quien llama: sin memoria propia.

use crate::capa::{Figura, Paso, Signo};
use crate::figura::{self, cercano, dist2, partir, Tramo, MAX_TRAMOS, NADA, P};
use motor::q64::Q64;

/// No entró en lo que dio quien llama.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lleno;

pub struct Escritor<'a> {
    buf: &'a mut [u8],
    /// Cuántos bytes se escribieron.
    pub largo: usize,
    /// Milímetros por punto de la cara.
    punto: Q64,
    /// Dónde cae el punto (0, 0) de la cara y su superficie (mm), cuántos milímetros es una unidad
    /// de profundidad y cuántos decimales se escriben (`None`: el decimal exacto, para quien vuelve
    /// a escribir el programa con los suyos).
    origen: (Q64, Q64),
    superficie: Q64,
    punto_z: Q64,
    decimales: Option<u32>,
    /// Altura de viaje (mm).
    seguro: Q64,
    /// Avance de corte y de bajada (mm/min): la media de partida.
    avance: Q64,
    avance_z: Q64,
    /// La herramienta en uso: número (también su registro D) y radio en puntos.
    numero: u8,
    radio: usize,
    /// Profundidad de la capa (puntos).
    fondo: usize,
    /// Arriba: lo próximo tiene que bajar.
    arriba: bool,
    /// Los tramos de las figuras de contorno (los de la capa).
    tramos: &'a [Tramo],
    /// La vuelta abierta (entre Empieza y Termina): su recorrido en el orden de la máquina, desde
    /// dónde falta, el punto de entrada y salida y dónde va la herramienta (puntos).
    ruta: [Tramo; MAX_TRAMOS + 1],
    n_ruta: usize,
    i_ruta: usize,
    abierta: bool,
    afuera: P,
    actual: P,
    /// Terminó una vuelta y la herramienta sigue abajo en su punto de salida: si la próxima entra
    /// ahí mismo (el nivel siguiente de la misma figura), baja sin levantar.
    quieto_en: Option<(Q64, Q64)>,
    /// La vuelta que sigue entra por aquí (puntos) y no a dos radios (lo dijo el tensor).
    entrada: Option<(Q64, Q64)>,
}

impl<'a> Escritor<'a> {
    pub fn nuevo(buf: &'a mut [u8], punto: Q64, seguro: Q64, avance: Q64, avance_z: Q64) -> Self {
        Self { buf, largo: 0, punto, origen: (Q64::CERO, Q64::CERO), superficie: Q64::CERO, punto_z: punto, decimales: Some(4), seguro, avance, avance_z, numero: 0, radio: 0, fondo: 0, arriba: true, tramos: &[], ruta: [NADA; MAX_TRAMOS + 1], n_ruta: 0, i_ruta: 0, abierta: false, afuera: (Q64::CERO, Q64::CERO), actual: (Q64::CERO, Q64::CERO), quieto_en: None, entrada: None }
    }

    /// La cara en la máquina: dónde cae su punto (0, 0) y su superficie (mm), y cuántos milímetros
    /// es una unidad de profundidad (de fábrica: el punto de la cara, con la superficie en 0).
    pub fn con_lugar(mut self, origen: (Q64, Q64), superficie: Q64, punto_z: Q64) -> Self {
        self.origen = origen;
        self.superficie = superficie;
        self.punto_z = punto_z;
        self
    }

    /// Los decimales del programa (`None`: el decimal exacto).
    pub fn con_decimales(mut self, decimales: Option<u32>) -> Self {
        self.decimales = decimales;
        self
    }

    /// Los tramos de las figuras de contorno de la capa.
    pub fn con_tramos(mut self, tramos: &'a [Tramo]) -> Self {
        self.tramos = tramos;
        self
    }

    /// Cambia los tramos (otra capa).
    pub fn tramos(&mut self, tramos: &'a [Tramo]) {
        self.tramos = tramos;
    }

    /// Lo escrito.
    pub fn texto(&self) -> &[u8] {
        &self.buf[..self.largo]
    }

    fn poner(&mut self, s: &str) -> Result<(), Lleno> {
        let b = s.as_bytes();
        let fin = self.largo + b.len();
        if fin > self.buf.len() {
            return Err(Lleno);
        }
        self.buf[self.largo..fin].copy_from_slice(b);
        self.largo = fin;
        Ok(())
    }

    /// « X12.5»: una letra y su valor en milímetros.
    fn valor(&mut self, letra: &str, v: Q64) -> Result<(), Lleno> {
        let mut b = [0u8; 48];
        self.poner(" ")?;
        self.poner(letra)?;
        self.poner(match self.decimales {
            Some(d) => v.escribir_corto(d, &mut b),
            None => v.escribir_justo(&mut b),
        })
    }

    /// Un punto de la cara, en milímetros de la máquina.
    fn mx(&self, x: usize) -> Q64 {
        self.qx(Q64::de_entero(x as i64))
    }

    fn my(&self, y: usize) -> Q64 {
        self.qy(Q64::de_entero(y as i64))
    }

    fn qx(&self, v: Q64) -> Q64 {
        self.origen.0 + self.punto.mul(v)
    }

    fn qy(&self, v: Q64) -> Q64 {
        self.origen.1 + self.punto.mul(v)
    }

    fn z_fondo(&self) -> Q64 {
        self.superficie - self.punto_z.mul(Q64::de_entero(self.fondo as i64))
    }

    fn subir(&mut self) -> Result<(), Lleno> {
        self.quieto_en = None;
        if !self.arriba {
            self.poner("G0")?;
            self.valor("Z", self.seguro)?;
            self.poner("\n")?;
            self.arriba = true;
        }
        Ok(())
    }

    fn ir(&mut self, g: &str, x: Q64, y: Q64) -> Result<(), Lleno> {
        self.poner(g)?;
        self.valor("X", x)?;
        self.valor("Y", y)?;
        Ok(())
    }

    /// Viaja arriba hasta (x, y) y baja al fondo.
    fn entrar(&mut self, x: Q64, y: Q64) -> Result<(), Lleno> {
        if self.quieto_en.take() == Some((x, y)) && !self.arriba {
            self.poner("G1")?;
        } else {
            self.subir()?;
            self.ir("G0", x, y)?;
            self.poner("\nG1")?;
        }
        self.valor("Z", self.z_fondo())?;
        self.valor("F", self.avance_z)?;
        self.poner("\n")?;
        self.arriba = false;
        Ok(())
    }

    pub fn cabecera(&mut self) -> Result<(), Lleno> {
        self.poner("G21 G90 G17 G40 G54\n")
    }

    /// Cambio de herramienta: su número es también su registro D (el radio lo carga el operario en
    /// la tabla del control). `fondo`: la profundidad de la capa, en puntos.
    pub fn herramienta(&mut self, numero: u8, radio: usize, fondo: usize) -> Result<(), Lleno> {
        self.subir()?;
        self.usar(numero, radio, fondo);
        let mut b = [0u8; 4];
        let n = escribir_u8(numero, &mut b);
        self.poner("T")?;
        self.poner(core::str::from_utf8(&b[..n]).unwrap_or("0"))?;
        self.poner(" M6\nM3\n")?;
        self.poner("G0")?;
        self.valor("Z", self.seguro)?;
        self.poner("\n")
    }

    /// La herramienta que ya está puesta (el cambio lo escribe quien llama): su número (también su
    /// registro D), su radio en puntos y la profundidad de la capa.
    pub fn usar(&mut self, numero: u8, radio: usize, fondo: usize) {
        self.numero = numero;
        self.radio = radio;
        self.fondo = fondo;
    }

    /// Levanta a la altura de viaje, si está abajo.
    pub fn levantar(&mut self) -> Result<(), Lleno> {
        self.subir()
    }

    /// Escribe un paso del tensor.
    pub fn paso(&mut self, p: Paso) -> Result<(), Lleno> {
        match p {
            Paso::Pedazo => self.subir(),
            Paso::Bajar { x, y } => {
                self.entrar(self.mx(x), self.my(y))?;
                self.subir()
            }
            Paso::Fila { y, x0, x1, al_reves, enlazada } => {
                let (desde, hasta) = if al_reves { (x1, x0) } else { (x0, x1) };
                if enlazada && !self.arriba && self.quieto_en.is_none() {
                    self.ir("G1", self.mx(desde), self.my(y))?;
                    self.valor("F", self.avance)?;
                    self.poner("\n")?;
                } else {
                    self.entrar(self.mx(desde), self.my(y))?;
                }
                self.ir("G1", self.mx(hasta), self.my(y))?;
                self.valor("F", self.avance)?;
                self.poner("\n")
            }
            Paso::Vuelta(f, signo) => {
                self.empezar(f, signo)?;
                self.terminar()
            }
            Paso::Entrada { x, y } => {
                self.entrada = Some((x, y));
                Ok(())
            }
            Paso::Nivel(z) => {
                self.fondo = z;
                Ok(())
            }
            Paso::Empieza(f, signo) => self.empezar(f, signo),
            Paso::Saltito { x, y, z } => self.saltito(x, y, z),
            Paso::Termina => self.terminar(),
            Paso::Orientar { a, c } => {
                self.subir()?;
                self.poner("G0")?;
                self.valor("A", Q64::de_entero(a as i64))?;
                self.valor("C", Q64::de_entero(c as i64))?;
                self.poner("\n")
            }
            Paso::Tallar { x, y, z_um, fila_nueva } => {
                let z = self.superficie - Q64::de_fraccion(z_um as i64, 1000);
                if fila_nueva {
                    self.subir()?;
                    self.ir("G0", self.mx(x), self.my(y))?;
                    self.poner("\nG1")?;
                    self.valor("Z", z)?;
                    self.valor("F", self.avance_z)?;
                    self.arriba = false;
                } else {
                    self.ir("G1", self.mx(x), self.my(y))?;
                    self.valor("Z", z)?;
                    self.valor("F", self.avance)?;
                }
                self.poner("\n")
            }
            Paso::Trazo(Figura::Linea { x0, y0, x1, y1 }) => {
                self.entrar(self.mx(x0), self.my(y0))?;
                self.ir("G1", self.mx(x1), self.my(y1))?;
                self.valor("F", self.avance)?;
                self.poner("\n")?;
                self.subir()
            }
            Paso::Trazo(f @ Figura::Contorno { .. }) => {
                // Los tramos exactos de la figura, de punta a punta, sin compensar.
                let (todos, mut buf) = (self.tramos, [NADA; 4]);
                let tramos = f.tramos(todos, &mut buf);
                let Some(&primero) = tramos.first() else { return Ok(()) };
                let a = match primero {
                    Tramo::Recta { a, .. } | Tramo::Arco { a, .. } => a,
                };
                self.entrar(self.qx(a.0), self.qy(a.1))?;
                self.actual = a;
                for &t in tramos {
                    self.tramo(t)?;
                }
                self.subir()
            }
            Paso::Trazo(_) => Ok(()),
        }
    }

    /// El registro D de la herramienta en uso.
    fn d(&mut self) -> Result<(), Lleno> {
        let mut b = [0u8; 4];
        let n = escribir_u8(self.numero, &mut b);
        self.poner("G41 D")?;
        self.poner(core::str::from_utf8(&b[..n]).unwrap_or("0"))?;
        self.poner(" ")
    }

    /// Empieza la vuelta exacta de una figura con G41 (la herramienta a la izquierda del camino),
    /// sea cual sea: sus tramos. Si se come, en sentido antihorario (la herramienta queda adentro);
    /// si queda, en horario (afuera). Empieza en el medio de la recta más larga (si no hay rectas, en
    /// la punta del primer arco), entra por un punto a dos radios de ahí, del lado de la herramienta,
    /// y llega a la figura compensando.
    fn empezar(&mut self, f: Figura, signo: Signo) -> Result<(), Lleno> {
        if matches!(f, Figura::Linea { .. }) {
            return Ok(());
        }
        let mut buf = [NADA; 4];
        let tramos = f.tramos(self.tramos, &mut buf);
        let Some(r) = figura::recorrido(tramos, signo == Signo::Come, &mut self.ruta) else { return Ok(()) };
        let (m, a, dir) = (r.n, r.arranque, r.direccion);
        // La normal de la izquierda del camino, a dos radios, o donde dijo el tensor.
        let largo = (dir.0.mul(dir.0) + dir.1.mul(dir.1)).raiz();
        let d = Q64::de_entero(2 * self.radio as i64);
        let p = match self.entrada.take() {
            Some(p) => p,
            None => (a.0 - dir.1.mul(d) / largo, a.1 + dir.0.mul(d) / largo),
        };
        self.entrar(self.qx(p.0), self.qy(p.1))?;
        self.d()?;
        self.ir("G1", self.qx(a.0), self.qy(a.1))?;
        self.valor("F", self.avance)?;
        self.poner("\n")?;
        (self.n_ruta, self.i_ruta, self.abierta, self.afuera, self.actual) = (m, 0, true, p, a);
        Ok(())
    }

    /// Escribe un tramo desde donde está la herramienta.
    fn tramo(&mut self, t: Tramo) -> Result<(), Lleno> {
        match t {
            Tramo::Recta { b, .. } => {
                self.ir("G1", self.qx(b.0), self.qy(b.1))?;
                self.actual = b;
            }
            Tramo::Arco { c, b, antihorario, .. } => {
                self.ir(if antihorario { "G3" } else { "G2" }, self.qx(b.0), self.qy(b.1))?;
                self.valor("I", self.punto.mul(c.0 - self.actual.0))?;
                self.valor("J", self.punto.mul(c.1 - self.actual.1))?;
                self.actual = b;
            }
        }
        self.valor("F", self.avance)?;
        self.poner("\n")
    }

    /// Un saltito de la vuelta abierta: sigue la figura hasta el punto de ella más cercano a (x, y)
    /// (la forma la da el sketch; los bits dijeron dónde) y cambia a la profundidad z.
    fn saltito(&mut self, x: usize, y: usize, z: usize) -> Result<(), Lleno> {
        if !self.abierta {
            return Ok(());
        }
        let p = (Q64::de_entero(x as i64), Q64::de_entero(y as i64));
        let mut mejor = (Q64::MAX, self.i_ruta, p);
        for j in self.i_ruta..self.n_ruta {
            let c = cercano(self.ruta[j], p);
            let d = dist2(c, p);
            if d < mejor.0 {
                mejor = (d, j, c);
            }
        }
        let (_, j, c) = mejor;
        for k in self.i_ruta..j {
            self.tramo(self.ruta[k])?;
        }
        // El tramo j hasta el punto, y lo que falta de él queda para después.
        let (hasta, resto) = partir(self.ruta[j], self.actual, c);
        self.tramo(hasta)?;
        self.ruta[j] = resto;
        self.i_ruta = j;
        self.fondo = z;
        self.poner("G1")?;
        self.valor("Z", self.z_fondo())?;
        self.valor("F", self.avance_z)?;
        self.poner("\n")
    }

    /// Cierra la vuelta abierta (lo que falta, hasta volver al comienzo) y sale por el punto de
    /// entrada, sin compensación. Queda abajo: si la próxima vuelta entra ahí, baja sin levantar.
    fn terminar(&mut self) -> Result<(), Lleno> {
        if !self.abierta {
            return Ok(());
        }
        self.abierta = false;
        for k in self.i_ruta..self.n_ruta {
            self.tramo(self.ruta[k])?;
        }
        let p = self.afuera;
        self.poner("G40")?;
        self.ir(" G1", self.qx(p.0), self.qy(p.1))?;
        self.valor("F", self.avance)?;
        self.poner("\n")?;
        self.quieto_en = Some((self.qx(p.0), self.qy(p.1)));
        Ok(())
    }

    pub fn fin(&mut self) -> Result<(), Lleno> {
        self.subir()?;
        self.poner("M5\nM30\n")
    }
}

fn escribir_u8(v: u8, b: &mut [u8; 4]) -> usize {
    let mut t = [0u8; 3];
    let (mut v, mut n) = (v, 0);
    loop {
        t[n] = b'0' + v % 10;
        n += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    for i in 0..n {
        b[i] = t[n - 1 - i];
    }
    n
}
