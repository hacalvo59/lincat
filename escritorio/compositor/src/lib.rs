//! compositor: junta las capas de los widgets sobre la ventana.
//!
//! Norma de RustGraph: la ventana es la capa de abajo, se dibuja una vez y
//! nadie escribe en ella. Cada widget es un cubo de matrices (tabla de ids del
//! bus); cada matriz que se ve tiene su capa de píxeles propia, dibujada UNA
//! vez. Mover, rotar o escalar un widget cambia solo su transformación: el
//! compositor arma la salida en la zona que cambió copiando la ventana y
//! poniendo encima, por z, las capas a través de esa transformación. Ninguna
//! capa se redibuja ni se recalcula por moverse.
//!
//! Memoria: no pide nada. `main` le da la capa de la ventana (ancho × alto) y
//! una reserva de bloques iguales (`PX_BLOQUE` píxeles cada uno); cada capa
//! toma los bloques seguidos que necesita y los devuelve al rehacerse.
//!
//! Formato de una capa: color PREMULTIPLICADO en los mismos bits que la
//! pantalla y la opacidad en el byte de arriba. Se obtiene dibujando la capa
//! sobre negro (= color × opacidad) y sobre blanco: la diferencia da la
//! opacidad. Así sirven todas las primitivas de dibujo que ya existen.
//!
//! Cuentas enteras: Q64 exacto para la transformación y para recorrer
//! la capa, así armar por zonas da lo mismo, píxel a píxel, que armar todo.
#![no_std]

use rustgraph_aspecto::Paleta;
use escritorio::tabla_ids::{self, id, CONTROL, N_MATRICES, SIN_Z, TABLA};
use bus::Bus;
use motor::q64::Q64;
use motor::Rect;
use rustgraph_render::Surface;

mod catalogo;
pub use catalogo::DelCatalogo;

/// Píxeles de cada bloque de la reserva (64 × 64).
pub const PX_BLOQUE: usize = 64 * 64;
/// Tope de bloques que se administran (16 MB de capas).
pub const MAX_BLOQUES: usize = 1024;
/// Ids de objeto posibles (el campo ENTIDAD del registro tiene 7 bits).
pub const MAX_IDS: usize = 128;

/// Bytes que necesita una reserva de `n` bloques.
pub const fn bytes_bloques(n: usize) -> usize {
    n * PX_BLOQUE * 4
}

/// Píxeles de la capa de la ventana.
pub const fn px_ventana(ancho: u32, alto: u32) -> usize {
    ancho as usize * alto as usize
}

/// Bloques que ocupa una capa de `px` píxeles.
pub const fn bloques_para(px: usize) -> usize {
    px.div_ceil(PX_BLOQUE)
}

/// Lo que puede salir mal (nunca callado).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No quedan bloques seguidos para la capa.
    SinBloques,
    /// El id del objeto no entra en 7 bits.
    IdFueraDeRango,
    /// La capa de la ventana no tiene ancho × alto píxeles.
    VentanaChica,
    /// El formato de la pantalla no deja libre el byte de arriba.
    Formato,
}

/// Transformación de un widget en la pantalla, en Q64.64: centro (píxeles,
/// puede tener fracción) y la parte 2×2 de rotación × escala (local → pantalla).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Afin {
    pub centro_x: Q64,
    pub centro_y: Q64,
    pub a: Q64,
    pub b: Q64,
    pub c: Q64,
    pub d: Q64,
}

impl Afin {
    pub const fn en(centro_x: i32, centro_y: i32) -> Self {
        Self { centro_x: Q64::de_entero(centro_x as i64), centro_y: Q64::de_entero(centro_y as i64), a: Q64::UNO, b: Q64::CERO, c: Q64::CERO, d: Q64::UNO }
    }

    /// Inversa de la parte 2×2 (Q64). `None` si queda de canto.
    fn inversa(&self) -> Option<[Q64; 4]> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < Q64::de_fraccion(1, 4096) {
            return None;
        }
        Some([self.d / det, -(self.b / det), -(self.c / det), self.a / det])
    }

    /// Caja en pantalla del rect local `(x0, y0)–(x1, y1)` (píxeles base, origen en el centro).
    fn caja(&self, x0: Q64, y0: Q64, x1: Q64, y1: Q64) -> Rect {
        let mut min = (Q64::MAX, Q64::MAX);
        let mut max = (Q64::MIN, Q64::MIN);
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
            let px = self.centro_x + self.a * x + self.b * y;
            let py = self.centro_y + self.c * x + self.d * y;
            min = (min.0.min(px), min.1.min(py));
            max = (max.0.max(px), max.1.max(py));
        }
        // Piso del mínimo y techo del máximo, con un píxel de margen (bilineal).
        const CASI_UNO: i128 = (1 << 64) - 1;
        let ax = (min.0 .0 >> 64) as i32 - 1;
        let ay = (min.1 .0 >> 64) as i32 - 1;
        let bx = ((max.0 .0 + CASI_UNO) >> 64) as i32 + 1;
        let by = ((max.1 .0 + CASI_UNO) >> 64) as i32 + 1;
        Rect::new(ax, ay, (bx - ax).max(0) as u32, (by - ay).max(0) as u32)
    }

    /// Cuánto agranda (la raíz del determinante: con giro y escala pareja, la escala).
    pub fn escala(&self) -> Q64 {
        (self.a * self.d - self.b * self.c).abs().raiz()
    }
}

/// Densidades posibles de una capa: de 1/4 a 8 píxeles de capa por píxel base, de a 1/4.
pub const DENSIDAD_MIN: Q64 = Q64::de_fraccion(1, 4);
pub const DENSIDAD_MAX: Q64 = Q64::de_entero(8);

/// La densidad con que conviene dibujar una capa que se ve a `escala`: la escala misma, de a
/// 1/4, entre [`DENSIDAD_MIN`] y [`DENSIDAD_MAX`].
pub fn densidad_para(escala: Q64) -> Q64 {
    let cuartos = (escala * Q64::de_entero(4)).redondear().clamp(1, 32);
    Q64::de_fraccion(cuartos, 4)
}

/// ¿Hay que volver a dibujar la capa? Cuando se ve a más de 1,5 veces su densidad (se estira y
/// se desdibuja) o a menos de la mitad (se achica de más y pierde detalle).
pub fn hay_que_redibujar(escala: Q64, densidad: Q64) -> bool {
    let objetivo = densidad_para(escala);
    objetivo != densidad && (escala * Q64::de_entero(2) > densidad * Q64::de_entero(3) || escala * Q64::de_entero(2) < densidad)
}

/// Lo que un widget le ofrece al compositor. Todo en coordenadas locales: el
/// widget se dibuja recto, a escala 1; la transformación la pone el compositor.
pub trait Widget {
    /// Id del objeto (0..128).
    fn id(&self) -> u8;
    /// Byte de activación: 7 señales (una por matriz) + control (se compone).
    fn activas(&self) -> u8;
    /// Tamaño base, sin transformar.
    fn tamano(&self) -> (u32, u32);
    /// Lo que la matriz pinta fuera del tamaño base (la sombra, el borde).
    fn margen(&self, id_matriz: u8) -> u32;
    /// Dónde está en la pantalla. `None` si no se dibuja.
    fn afin(&self) -> Option<Afin>;
    /// Dibuja la matriz `id_matriz` en `r` sobre `s`, a `densidad` píxeles de capa por píxel
    /// base (`r` ya mide el tamaño base por la densidad). Más densidad = dibujar todo más
    /// grande (el texto, los radios, la sombra), no estirar.
    fn rasterizar(&self, id_matriz: u8, s: &Surface, r: Rect, densidad: Q64, p: &Paleta);
    /// ¿Se dibuja siempre a densidad 1? (Un widget del catálogo: su dibujo no sabe agrandar; al
    /// verse más grande, su capa se estira con bilineal.)
    fn densidad_fija(&self) -> bool {
        false
    }
}

/// Una referencia a un widget también es un widget (para pasar `&cuadro` o un valor armado en
/// el momento, como un objeto con su contenido).
impl<T: Widget + ?Sized> Widget for &T {
    fn id(&self) -> u8 {
        (**self).id()
    }
    fn activas(&self) -> u8 {
        (**self).activas()
    }
    fn tamano(&self) -> (u32, u32) {
        (**self).tamano()
    }
    fn margen(&self, m: u8) -> u32 {
        (**self).margen(m)
    }
    fn afin(&self) -> Option<Afin> {
        (**self).afin()
    }
    fn rasterizar(&self, m: u8, s: &Surface, r: Rect, densidad: Q64, p: &Paleta) {
        (**self).rasterizar(m, s, r, densidad, p)
    }
    fn densidad_fija(&self) -> bool {
        (**self).densidad_fija()
    }
}

/// Una capa: dónde están sus píxeles en la reserva y qué tamaño tiene.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct Capa {
    ini: u16,
    n: u16,
    ancho: u16,
    alto: u16,
    /// Distancia del borde de la capa al borde del tamaño base.
    margen: u16,
    /// Tamaño base con que se dibujó, en píxeles de la capa (el base por la densidad).
    base_w: u16,
    base_h: u16,
    /// Píxeles de capa por píxel base.
    densidad: Q64,
}

const SIN_CAPA: Option<Capa> = None;

/// Matrices que se dibujan, de abajo hacia arriba (por z de la tabla).
const fn orden_z() -> ([u8; N_MATRICES], usize) {
    let mut ids = [0u8; N_MATRICES];
    let mut n = 0;
    let mut z = 0u16;
    while z < SIN_Z as u16 {
        let mut i = 0;
        while i < N_MATRICES {
            if TABLA[i].z as u16 == z {
                ids[n] = TABLA[i].id;
                n += 1;
            }
            i += 1;
        }
        z += 1;
    }
    (ids, n)
}
const ORDEN_Z: ([u8; N_MATRICES], usize) = orden_z();

/// Matrices por jerarquía (la primera se atiende primero).
const fn orden_jerarquia() -> [u8; N_MATRICES] {
    let mut ids = [0u8; N_MATRICES];
    let mut n = 0;
    let mut j = 0u16;
    while j <= u8::MAX as u16 && n < N_MATRICES {
        let mut i = 0;
        while i < N_MATRICES {
            if TABLA[i].jerarquia as u16 == j {
                ids[n] = TABLA[i].id;
                n += 1;
            }
            i += 1;
        }
        j += 1;
    }
    ids
}
const ORDEN_JERARQUIA: [u8; N_MATRICES] = orden_jerarquia();

pub struct Compositor<'a> {
    ancho: u32,
    alto: u32,
    ventana: &'a mut [u32],
    bloques: &'a mut [u32],
    n_bloques: usize,
    libres: [u64; MAX_BLOQUES / 64],
    capas: [[Option<Capa>; N_MATRICES]; MAX_IDS],
    /// Zona que ocupó cada objeto la última vez (para el daño).
    pintado: [Rect; MAX_IDS],
    /// Avisos de matrices que esperan su ciclo (bit n = matriz n).
    pendientes: [u8; MAX_IDS],
    /// Densidad con que se dibujan las capas de cada objeto (sigue a su escala).
    densidad: [Q64; MAX_IDS],
    /// Bit i = el objeto i va en un plano de la placa (no se mezcla en la pantalla).
    en_plano: u128,
    /// Bit i = sus capas se redibujaron: hay que volver a aplanarlo en su plano.
    plano_sucio: u128,
    formato: Surface,
    /// Píxeles de salida armados desde el arranque (prueba de cuánto trabajo hay).
    pub px_armados: u64,
    /// Capas dibujadas desde el arranque.
    pub capas_dibujadas: u32,
}

impl<'a> Compositor<'a> {
    /// `ventana`: ancho × alto píxeles; `bloques`: la reserva (múltiplo de
    /// `PX_BLOQUE`); `formato`: una vista de la pantalla, para usar sus bits.
    pub fn nuevo(ancho: u32, alto: u32, ventana: &'a mut [u32], bloques: &'a mut [u32], formato: &Surface) -> Result<Self, Error> {
        if ventana.len() < px_ventana(ancho, alto) {
            return Err(Error::VentanaChica);
        }
        // El byte de arriba queda para la opacidad.
        let blanco = formato.pack(rustgraph_render::Rgb::new(255, 255, 255));
        if blanco & 0xFF00_0000 != 0 {
            return Err(Error::Formato);
        }
        let n_bloques = (bloques.len() / PX_BLOQUE).min(MAX_BLOQUES);
        let mut libres = [0u64; MAX_BLOQUES / 64];
        for (i, l) in libres.iter_mut().enumerate() {
            let desde = i * 64;
            *l = if desde + 64 <= n_bloques {
                u64::MAX
            } else if desde < n_bloques {
                (1u64 << (n_bloques - desde)) - 1
            } else {
                0
            };
        }
        // SAFETY: solo se copia el formato; el puntero no se usa.
        let formato = unsafe { formato.mismo_formato(core::ptr::null_mut(), 0, 0, 0) };
        Ok(Self {
            ancho,
            alto,
            ventana,
            bloques,
            n_bloques,
            libres,
            capas: [[SIN_CAPA; N_MATRICES]; MAX_IDS],
            pintado: [Rect::new(0, 0, 0, 0); MAX_IDS],
            pendientes: [0; MAX_IDS],
            densidad: [Q64::UNO; MAX_IDS],
            en_plano: 0,
            plano_sucio: 0,
            formato,
            px_armados: 0,
            capas_dibujadas: 0,
        })
    }

    /// Cambia el formato de color (otra pantalla): las capas viejas no sirven
    /// y se sueltan; hay que volver a dibujarlas.
    pub fn fijar_formato(&mut self, formato: &Surface) -> Result<(), Error> {
        let blanco = formato.pack(rustgraph_render::Rgb::new(255, 255, 255));
        if blanco & 0xFF00_0000 != 0 {
            return Err(Error::Formato);
        }
        if canales(formato) != canales(&self.formato) {
            for oid in 0..MAX_IDS as u8 {
                self.quitar(oid);
            }
        }
        // SAFETY: solo se copia el formato; el puntero no se usa.
        self.formato = unsafe { formato.mismo_formato(core::ptr::null_mut(), 0, 0, 0) };
        Ok(())
    }

    pub const fn pantalla(&self) -> Rect {
        Rect::new(0, 0, self.ancho, self.alto)
    }

    /// La capa de la ventana, para dibujarla (una vez, o cuando cambia ella misma).
    pub fn ventana(&mut self) -> Surface {
        // SAFETY: `ventana` tiene ancho × alto píxeles y vive lo que el compositor.
        unsafe { self.formato.mismo_formato(self.ventana.as_mut_ptr(), self.ancho, self.alto, self.ancho) }
    }

    /// Bloques libres que quedan.
    pub fn bloques_libres(&self) -> usize {
        self.libres.iter().map(|l| l.count_ones() as usize).sum()
    }

    pub const fn bloques_totales(&self) -> usize {
        self.n_bloques
    }

    // ── Reserva de bloques ───────────────────────────────────────────

    fn libre(&self, b: usize) -> bool {
        self.libres[b / 64] & (1 << (b % 64)) != 0
    }

    fn marcar_bloques(&mut self, ini: usize, n: usize, libre: bool) {
        for b in ini..ini + n {
            if libre {
                self.libres[b / 64] |= 1 << (b % 64);
            } else {
                self.libres[b / 64] &= !(1 << (b % 64));
            }
        }
    }

    /// Los primeros `n` bloques seguidos libres.
    fn tomar(&mut self, n: usize) -> Result<usize, Error> {
        let mut ini = 0;
        while ini + n <= self.n_bloques {
            match (ini..ini + n).find(|&b| !self.libre(b)) {
                None => {
                    self.marcar_bloques(ini, n, false);
                    return Ok(ini);
                }
                Some(ocupado) => ini = ocupado + 1,
            }
        }
        Err(Error::SinBloques)
    }

    fn pixeles(&mut self, ini: usize, n: usize) -> &mut [u32] {
        &mut self.bloques[ini * PX_BLOQUE..(ini + n) * PX_BLOQUE]
    }

    // ── Capas ────────────────────────────────────────────────────────

    /// Suelta todas las capas del objeto `id` (ya no se compone).
    pub fn quitar(&mut self, id: u8) {
        if (id as usize) < MAX_IDS {
            for m in 0..N_MATRICES {
                self.soltar(id, m);
            }
            self.pendientes[id as usize] = 0;
        }
    }

    fn soltar(&mut self, id: u8, m: usize) {
        if let Some(c) = self.capas[id as usize][m].take() {
            self.marcar_bloques(c.ini as usize, c.n as usize, true);
        }
    }

    /// ¿El objeto tiene dibujada la matriz `m`?
    pub fn tiene_capa(&self, id: u8, m: u8) -> bool {
        (id as usize) < MAX_IDS && (m as usize) < N_MATRICES && self.capas[id as usize][m as usize].is_some()
    }

    /// Densidad con que se dibujan las capas del objeto `id`.
    pub fn densidad(&self, id: u8) -> Q64 {
        self.densidad.get(id as usize).copied().unwrap_or(Q64::UNO)
    }

    /// Dibuja UNA vez la matriz `m` del widget en su capa, a la densidad del objeto. Si no
    /// quedan bloques para esa densidad, prueba con la mitad hasta 1 (la capa queda más chica
    /// y se estira, pero se ve); a densidad 1 sin bloques, es el error. Si la matriz está
    /// apagada o no se dibuja (la transformación), suelta la capa que hubiera.
    pub fn rasterizar<W: Widget + ?Sized>(&mut self, w: &W, m: u8, p: &Paleta) -> Result<(), Error> {
        let oid = w.id();
        if oid as usize >= MAX_IDS {
            return Err(Error::IdFueraDeRango);
        }
        let mut d = self.densidad[oid as usize];
        loop {
            match self.rasterizar_a(w, m, p, d) {
                Err(Error::SinBloques) if d > Q64::UNO => d = (d * Q64::MEDIO).max(Q64::UNO),
                r => return r,
            }
        }
    }

    fn rasterizar_a<W: Widget + ?Sized>(&mut self, w: &W, m: u8, p: &Paleta, densidad: Q64) -> Result<(), Error> {
        let oid = w.id();
        self.soltar(oid, m as usize);
        let Some(def) = tabla_ids::de(m) else { return Ok(()) };
        if def.z == SIN_Z || !tabla_ids::encendida(w.activas(), m) {
            return Ok(());
        }
        let (bw0, bh0) = w.tamano();
        if bw0 == 0 || bh0 == 0 {
            return Ok(());
        }
        // A la densidad: el tamaño base redondeado y el margen hacia arriba (que no se corte).
        let por_d = |v: u32| (Q64::de_entero(v as i64) * densidad).redondear().max(1) as u32;
        let (bw, bh) = (por_d(bw0), por_d(bh0));
        let margen = ((Q64::de_entero(w.margen(m) as i64) * densidad).0 + ((1i128 << 64) - 1) >> 64).clamp(0, 255) as u32;
        let (cw, ch) = (bw + 2 * margen, bh + 2 * margen);
        if cw > u16::MAX as u32 || ch > u16::MAX as u32 {
            return Err(Error::SinBloques);
        }
        let px = cw as usize * ch as usize;
        let n = bloques_para(px);
        let ini = self.tomar(n)?;
        // Borrador para el pase sobre blanco (se devuelve al terminar).
        let borrador = match self.tomar(n) {
            Ok(b) => b,
            Err(e) => {
                self.marcar_bloques(ini, n, true);
                return Err(e);
            }
        };
        let r = Rect::new(margen as i32, margen as i32, bw, bh);
        let negro = rustgraph_render::Rgb::new(0, 0, 0);
        let blanco = rustgraph_render::Rgb::new(255, 255, 255);
        let formato = self.formato;
        let sobre_negro = {
            let pix = self.pixeles(ini, n);
            // SAFETY: la vista cubre `px` píxeles de esta porción de la reserva.
            unsafe { formato.mismo_formato(pix.as_mut_ptr(), cw, ch, cw) }
        };
        let sobre_blanco = {
            let pix = self.pixeles(borrador, n);
            // SAFETY: ídem, en el borrador.
            unsafe { formato.mismo_formato(pix.as_mut_ptr(), cw, ch, cw) }
        };
        sobre_negro.clear(negro);
        sobre_blanco.clear(blanco);
        w.rasterizar(m, &sobre_negro, r, densidad, p);
        w.rasterizar(m, &sobre_blanco, r, densidad, p);
        // Opacidad = 255 − (blanco − negro), promedio de los tres canales.
        let (ro, go, bo) = canales(&formato);
        let base = ini * PX_BLOQUE;
        let base_b = borrador * PX_BLOQUE;
        for i in 0..px {
            let pn = self.bloques[base + i];
            let pb = self.bloques[base_b + i];
            let dif = |o: u32| ((pb >> o) & 0xFF) as i32 - ((pn >> o) & 0xFF) as i32;
            let a = (255 - (dif(ro) + dif(go) + dif(bo) + 1) / 3).clamp(0, 255) as u32;
            // El color sobre negro ya está premultiplicado; nunca más que la opacidad.
            let c = |o: u32| ((pn >> o) & 0xFF).min(a) << o;
            self.bloques[base + i] = (a << 24) | c(ro) | c(go) | c(bo);
        }
        self.marcar_bloques(borrador, n, true);
        self.capas[oid as usize][m as usize] = Some(Capa { ini: ini as u16, n: n as u16, ancho: cw as u16, alto: ch as u16, margen: margen as u16, base_w: bw as u16, base_h: bh as u16, densidad });
        self.capas_dibujadas += 1;
        Ok(())
    }

    /// Dibuja todas las matrices encendidas del widget (al aparecer).
    pub fn rasterizar_todo<W: Widget + ?Sized>(&mut self, w: &W, p: &Paleta) -> Result<(), Error> {
        for m in 0..N_MATRICES as u8 {
            self.rasterizar(w, m, p)?;
        }
        Ok(())
    }

    /// Lo que ocupa el widget en la pantalla con todas sus capas.
    pub fn area<W: Widget + ?Sized>(&self, w: &W) -> Rect {
        let oid = w.id() as usize;
        let Some(af) = w.afin() else { return Rect::new(0, 0, 0, 0) };
        if oid >= MAX_IDS || w.activas() & CONTROL == 0 {
            return Rect::new(0, 0, 0, 0);
        }
        let mut caja = Rect::new(0, 0, 0, 0);
        for c in self.capas[oid].iter().flatten() {
            // Las puntas de la capa en píxeles base (la capa mide su densidad por píxel base).
            let base = |v: i32| Q64::de_entero(v as i64) / c.densidad;
            let (x0, y0) = (-(c.base_w as i32 / 2) - c.margen as i32, -(c.base_h as i32 / 2) - c.margen as i32);
            caja = caja.union(&af.caja(base(x0), base(y0), base(x0 + c.ancho as i32), base(y0 + c.alto as i32)));
        }
        caja
    }

    /// Zona a rearmar porque el widget cambió: (donde estaba, donde está).
    /// Después de llamarla, «donde estaba» pasa a ser «donde está».
    pub fn tomar_danio<W: Widget + ?Sized>(&mut self, w: &W) -> (Rect, Rect) {
        let ahora = self.area(w);
        let oid = w.id() as usize;
        // Un id fuera de la tabla no se compone (como en `pintar` y `aviso`): no se guarda nada.
        // Antes se llevaba al último lugar y pisaba lo del objeto 127.
        if oid >= MAX_IDS {
            return (ahora, ahora);
        }
        let antes = core::mem::replace(&mut self.pintado[oid], ahora);
        (antes, ahora)
    }

    // ── Avisos del bus ───────────────────────────────────────────────

    /// Atiende los avisos de cambio de matriz en la vuelta `t`:
    /// - matriz 0 (transformación): solo marca la zona vieja y la nueva;
    /// - otra matriz: queda pendiente y se redibuja su capa cuando le toca
    ///   por su ciclo, en orden de jerarquía; lo que no toca, espera.
    ///
    /// `buscar(id)` da el widget; `marcar(r)` recibe cada zona dañada.
    pub fn atender<W: Widget>(
        &mut self,
        bus: &Bus,
        t: u32,
        p: &Paleta,
        buscar: impl Fn(u8) -> Option<W>,
        mut marcar: impl FnMut(Rect),
    ) -> Result<(), Error> {
        while let Some(ev) = bus.recibir() {
            let Some(r) = ev.registro() else { continue };
            if r.es_cambio_capa() {
                self.aviso(r.entidad(), r.matriz(), &buscar, &mut marcar);
            }
        }
        self.atender_pendientes(t, p, buscar, marcar)
    }

    /// Un aviso suelto («la matriz `m` del objeto `oid` cambió»), para quien
    /// lee el bus por su cuenta. La transformación marca su zona enseguida;
    /// lo demás queda pendiente para `atender_pendientes`.
    pub fn aviso<W: Widget>(&mut self, oid: u8, m: u8, buscar: impl Fn(u8) -> Option<W>, mut marcar: impl FnMut(Rect)) {
        if oid as usize >= MAX_IDS || m as usize >= N_MATRICES {
            return;
        }
        if m == id::TRANSFORMACION {
            if let Some(w) = buscar(oid) {
                let (antes, ahora) = self.tomar_danio(&w);
                // En un plano, moverlo no daña la pantalla: lo mueve la placa.
                if !self.esta_en_plano(oid) {
                    marcar(antes);
                    marcar(ahora);
                }
                // ¿Se agrandó (o achicó) mucho? Sus capas se vuelven a dibujar a la escala nueva,
                // cada una cuando le toca por su ciclo (mientras, se ve la vieja estirada).
                if let Some(af) = w.afin() {
                    let esc = af.escala();
                    let o = oid as usize;
                    if !w.densidad_fija() && hay_que_redibujar(esc, self.densidad[o]) {
                        self.densidad[o] = densidad_para(esc);
                        for (mm, c) in self.capas[o].iter().enumerate() {
                            if c.is_some() {
                                self.pendientes[o] |= 1 << mm;
                            }
                        }
                    }
                }
            }
        } else {
            self.pendientes[oid as usize] |= 1 << m;
        }
    }

    /// Redibuja las capas pendientes a las que les toca la vuelta `t`, en
    /// orden de jerarquía; lo que no toca, espera.
    pub fn atender_pendientes<W: Widget>(&mut self, t: u32, p: &Paleta, buscar: impl Fn(u8) -> Option<W>, mut marcar: impl FnMut(Rect)) -> Result<(), Error> {
        for oid in 0..MAX_IDS {
            if self.pendientes[oid] == 0 {
                continue;
            }
            let Some(w) = buscar(oid as u8) else {
                self.pendientes[oid] = 0;
                continue;
            };
            let mut hecho = false;
            for &m in &ORDEN_JERARQUIA {
                if self.pendientes[oid] & (1 << m) != 0 && tabla_ids::toca_en(m, t) {
                    self.rasterizar(&w, m, p)?;
                    self.pendientes[oid] &= !(1 << m);
                    hecho = true;
                }
            }
            if hecho {
                let (antes, ahora) = self.tomar_danio(&w);
                if self.esta_en_plano(oid as u8) {
                    self.plano_sucio |= 1 << oid;
                } else {
                    marcar(antes);
                    marcar(ahora);
                }
            }
        }
        Ok(())
    }

    /// Matrices del objeto que esperan su ciclo (bit n = matriz n).
    pub fn pendientes(&self, id: u8) -> u8 {
        self.pendientes.get(id as usize).copied().unwrap_or(0)
    }

    // ── Planos de la placa ───────────────────────────────────────────

    /// ¿Puede ir a un plano? Solo sin giro (los planos se mueven y se escalan, no giran).
    pub fn puede_ir_a_plano(af: &Afin) -> bool {
        af.b == Q64::CERO && af.c == Q64::CERO && af.a > Q64::CERO && af.d > Q64::CERO
    }

    /// Pone (o saca) el objeto `id` de un plano: en un plano no se mezcla en la pantalla.
    /// Quien llama marca la zona del objeto para rearmarla (al subir, para borrarlo de la
    /// pantalla; al bajar, para dibujarlo de nuevo en ella).
    pub fn poner_en_plano(&mut self, id: u8, si: bool) {
        if (id as usize) < MAX_IDS {
            if si {
                self.en_plano |= 1 << id;
                self.plano_sucio |= 1 << id;
            } else {
                self.en_plano &= !(1 << id);
                self.plano_sucio &= !(1 << id);
            }
        }
    }

    pub fn esta_en_plano(&self, id: u8) -> bool {
        (id as usize) < MAX_IDS && self.en_plano & (1 << id) != 0
    }

    /// ¿Hay que volver a aplanarlo? (sus capas cambiaron). Lo deja en «no».
    pub fn tomar_plano_sucio(&mut self, id: u8) -> bool {
        let sucio = (id as usize) < MAX_IDS && self.plano_sucio & (1 << id) != 0;
        if sucio {
            self.plano_sucio &= !(1 << id);
        }
        sucio
    }

    /// Junta las capas del widget, con su opacidad, en `destino` (un plano: ARGB
    /// premultiplicado, que empieza transparente), con su escala pero sin moverlo: su esquina
    /// arriba a la izquierda queda en (0, 0). Devuelve dónde va en la pantalla (`None` si no se
    /// dibuja o gira). Al mostrarlo en ese rectángulo se ve igual que mezclado en la pantalla.
    pub fn aplanar<W: Widget>(&self, w: &W, destino: &Surface) -> Option<Rect> {
        let oid = w.id() as usize;
        let act = w.activas();
        if oid >= MAX_IDS || act & CONTROL == 0 {
            return None;
        }
        let af = w.afin()?;
        if !Self::puede_ir_a_plano(&af) {
            return None;
        }
        let zona = self.area(w);
        if zona.is_empty() {
            return None;
        }
        // El mismo widget corrido a (0, 0) del plano.
        let corrido = Afin { centro_x: af.centro_x - Q64::de_entero(zona.x as i64), centro_y: af.centro_y - Q64::de_entero(zona.y as i64), ..af };
        let inv = corrido.inversa()?;
        let local = Rect::new(0, 0, zona.w, zona.h);
        let z = local.intersect(&destino.bounds())?;
        let stride = destino.stride_px() as usize;
        let ptr = destino.puntero();
        for y in z.y..z.bottom() as i32 {
            // SAFETY: la fila y está dentro del destino.
            let fila = unsafe { core::slice::from_raw_parts_mut(ptr.add(y as usize * stride + z.x as usize), z.w as usize) };
            fila.fill(0);
        }
        let can = canales(&self.formato);
        for &m in &ORDEN_Z.0[..ORDEN_Z.1] {
            if !tabla_ids::encendida(act, m) {
                continue;
            }
            let Some(c) = self.capas[oid][m as usize] else { continue };
            self.poner_capa(ptr, stride, z, &corrido, &inv, &c, can, true);
        }
        Some(zona)
    }

    // ── Armar la salida ──────────────────────────────────────────────

    /// Arma `zona` de `salida`: la ventana abajo (copiada, no dibujada) y
    /// encima los widgets en el orden que vienen, cada uno con sus capas por
    /// z, a través de su transformación.
    pub fn componer<W: Widget>(&mut self, salida: &Surface, zona: Rect, widgets: impl Iterator<Item = W>) {
        let Some(z) = zona.intersect(&salida.bounds()).and_then(|z| z.intersect(&self.pantalla())) else { return };
        let stride = salida.stride_px() as usize;
        let destino = salida.puntero();
        // 1. La ventana, copiada tal cual.
        for y in z.y..z.bottom() as i32 {
            let fila = y as usize * self.ancho as usize;
            let origen = &self.ventana[fila + z.x as usize..fila + z.x as usize + z.w as usize];
            // SAFETY: (x, y) dentro de la salida (recortado a sus límites).
            let d = unsafe { core::slice::from_raw_parts_mut(destino.add(y as usize * stride + z.x as usize), z.w as usize) };
            d.copy_from_slice(origen);
        }
        self.px_armados += z.area();
        // 2. Los widgets encima.
        self.poner_widgets(salida, z, widgets);
    }

    /// Pone los widgets encima de lo que ya tiene `salida` en `zona` (sin
    /// copiar la ventana): para quien dibuja la ventana de cero, como la
    /// referencia de las pruebas.
    pub fn poner_widgets<W: Widget>(&self, salida: &Surface, zona: Rect, widgets: impl Iterator<Item = W>) {
        let Some(z) = zona.intersect(&salida.bounds()).and_then(|z| z.intersect(&self.pantalla())) else { return };
        let stride = salida.stride_px() as usize;
        let destino = salida.puntero();
        let (ro, go, bo) = canales(&self.formato);
        for w in widgets {
            let oid = w.id() as usize;
            let act = w.activas();
            if oid >= MAX_IDS || act & CONTROL == 0 || self.esta_en_plano(oid as u8) {
                continue;
            }
            let Some(af) = w.afin() else { continue };
            let Some(inv) = af.inversa() else { continue };
            for &m in &ORDEN_Z.0[..ORDEN_Z.1] {
                if !tabla_ids::encendida(act, m) {
                    continue;
                }
                let Some(c) = self.capas[oid][m as usize] else { continue };
                self.poner_capa(destino, stride, z, &af, &inv, &c, (ro, go, bo), false);
            }
        }
    }

    /// Pone una capa en la zona `z` de la salida, muestreando con bilineal.
    #[allow(clippy::too_many_arguments)]
    /// `alfa`: también acumula la opacidad en el byte de arriba (para aplanar sobre un plano
    /// transparente); sin ella, el byte de arriba queda en 0 (la pantalla).
    #[allow(clippy::too_many_arguments)]
    fn poner_capa(&self, destino: *mut u32, stride: usize, z: Rect, af: &Afin, inv: &[Q64; 4], c: &Capa, (ro, go, bo): (u32, u32, u32), alfa: bool) {
        let ox = c.base_w as i64 / 2 + c.margen as i64;
        let oy = c.base_h as i64 / 2 + c.margen as i64;
        let base = |v: i64| Q64::de_entero(v) / c.densidad;
        let Some(caja) = af.caja(base(-ox), base(-oy), base(c.ancho as i64 - ox), base(c.alto as i64 - oy)).intersect(&z) else { return };
        // De la pantalla a los píxeles de la capa: la inversa por la densidad.
        let inv = &[inv[0] * c.densidad, inv[1] * c.densidad, inv[2] * c.densidad, inv[3] * c.densidad];
        let pix = &self.bloques[c.ini as usize * PX_BLOQUE..];
        let (cw, ch) = (c.ancho as i64, c.alto as i64);
        let texel = |u: i64, v: i64| -> u32 {
            if u < 0 || v < 0 || u >= cw || v >= ch {
                0
            } else {
                pix[(v * cw + u) as usize]
            }
        };
        // Centro del píxel de pantalla relativo al centro del widget (Q64). La
        // capa se recorre en Q64 exacto: el inicio de cada fila se multiplica
        // una vez; por píxel solo se suma (i128, sin redondeos entre píxeles).
        let fx0 = Q64::de_entero(caja.x as i64) + Q64::MEDIO - af.centro_x;
        for y in caja.y..caja.bottom() as i32 {
            let fy = Q64::de_entero(y as i64) + Q64::MEDIO - af.centro_y;
            // u, v en Q64: local + origen de la capa − medio píxel (centros de texel).
            let mut u = (inv[0] * fx0 + inv[1] * fy).0 + (((ox as i128) << 64) - (1 << 63));
            let mut v = (inv[2] * fx0 + inv[3] * fy).0 + (((oy as i128) << 64) - (1 << 63));
            let (du, dv) = (inv[0].0, inv[2].0);
            // SAFETY: la fila y la caja están dentro de la salida.
            let fila = unsafe { core::slice::from_raw_parts_mut(destino.add(y as usize * stride + caja.x as usize), caja.w as usize) };
            for d in fila.iter_mut() {
                let (ui, vi) = ((u >> 64) as i64, (v >> 64) as i64);
                if ui >= -1 && vi >= -1 && ui < cw && vi < ch {
                    let (fu, fv) = (((u >> 56) & 0xFF) as u32, ((v >> 56) & 0xFF) as u32);
                    let (w00, w10) = ((256 - fu) * (256 - fv), fu * (256 - fv));
                    let (w01, w11) = ((256 - fu) * fv, fu * fv);
                    let (p00, p10, p01, p11) = (texel(ui, vi), texel(ui + 1, vi), texel(ui, vi + 1), texel(ui + 1, vi + 1));
                    let mezcla = |o: u32| -> u32 { (((p00 >> o) & 0xFF) * w00 + ((p10 >> o) & 0xFF) * w10 + ((p01 >> o) & 0xFF) * w01 + ((p11 >> o) & 0xFF) * w11 + 32768) >> 16 };
                    let a = mezcla(24);
                    if a > 0 {
                        let ia = 255 - a;
                        let canal = |o: u32| -> u32 {
                            let s = mezcla(o);
                            let dst = (*d >> o) & 0xFF;
                            ((s + (dst * ia + 127) / 255).min(255)) << o
                        };
                        let op = if alfa { ((a + (((*d >> 24) & 0xFF) * ia + 127) / 255).min(255)) << 24 } else { 0 };
                        *d = canal(ro) | canal(go) | canal(bo) | op;
                    }
                }
                u += du;
                v += dv;
            }
        }
    }
}

/// El objeto universal del bus (con la reserva de su contenido) es un widget: sus matrices se
/// dibujan rectas y el compositor pone su transformación (capa 0).
impl Widget for escritorio::objeto::ConContenido<'_, '_> {
    fn id(&self) -> u8 {
        self.objeto.id
    }
    fn activas(&self) -> u8 {
        self.objeto.activas()
    }
    fn tamano(&self) -> (u32, u32) {
        self.objeto.tamano_dibujado()
    }
    fn margen(&self, m: u8) -> u32 {
        self.objeto.margen(m)
    }
    fn afin(&self) -> Option<Afin> {
        let (centro_x, centro_y, [a, b, c, d]) = self.objeto.afin_2d();
        Some(Afin { centro_x, centro_y, a, b, c, d })
    }
    fn rasterizar(&self, m: u8, s: &Surface, r: Rect, densidad: Q64, p: &Paleta) {
        self.objeto.rasterizar(m, s, r, densidad, p, self.contenido);
    }
}

/// Bits de cada canal en el formato de la pantalla.
fn canales(s: &Surface) -> (u32, u32, u32) {
    let o = |c: rustgraph_render::Rgb| s.pack(c).trailing_zeros();
    (o(rustgraph_render::Rgb::new(255, 0, 0)), o(rustgraph_render::Rgb::new(0, 255, 0)), o(rustgraph_render::Rgb::new(0, 0, 255)))
}

#[cfg(test)]
mod tests;
