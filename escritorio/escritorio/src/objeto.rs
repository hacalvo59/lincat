//! ObjetoUniversal: la única pieza del escritorio (antes `Entidad` y `Ventana`).
//!
//! Un objeto es una pila de matrices de tamaño fijo, como un registro COBOL:
//!
//! ```text
//!   capa 0      → transformación (posición, rotación por cuaternión, escala)
//!   capa 1..=N  → matrices de contenido de ancho × alto celdas, del tamaño que se pida (z =
//!                 profundidad: la de número más alto se dibuja encima; 0 = transparente).
//!                 Sus celdas están en la reserva de contenido ([`crate::contenido`]) que da
//!                 `main`; una capa que no se creó no ocupa nada.
//! ```
//!
//! Cambiar la transformación (mover, rotar, escalar) toca SOLO la capa 0: las
//! matrices de contenido quedan intactas y solo se recompone dónde se dibujan.
//! Cada cambio levanta un bit en `sucio` (bit n = capa n). El escritorio
//! convierte esos bits en flags que viajan por el bus (`Bus::publicar_cambio_capa`);
//! el bus nunca transporta matrices, solo el aviso de qué capa de qué objeto cambió.
//! Quien dibuja usa el flag para repintar solo la zona vieja y la nueva del objeto.

use crate::contenido::{Contenido, ErrorContenido, Lamina};
use crate::tabla_ids::{self, id as matriz, CONTROL, N_MATRICES, SENALES};
use rustgraph_aspecto::{mezclar, Icono, Paleta};
/// 1,0 en Q16.16: solo para el dibujo local de la ventana girada (la excepción
/// de las normas de RustGraph).
const ONE: i32 = 1 << 16;
use motor::q64::{Cuaternion, Vector3, Q64};
use motor::{Point2D, Rect};
use rustgraph_render::{
    cobertura16, isqrt64, lut_sombra, Capa, Estilo, Lado, Pintura, Rgb, Surface, NORMAL,
};
use rustgraph_texto::{alto_texto, ancho_texto_con, dibujar_texto_con, Fuente};

// ── Tamaños fijos ────────────────────────────────────────────────────

/// Cantidad de capas de contenido (1..=CAPAS_CONTENIDO). La capa 0 es la transformación.
pub const CAPAS_CONTENIDO: usize = 3;
/// Número de la capa de transformación.
pub const CAPA_TRANSFORMACION: u8 = 0;

// ── Flags de estado (un byte, como un campo de registro) ────────────

/// Se dibuja y procesa.
pub const VISIBLE: u8 = 1 << 0;
/// Solo se ve la cabecera.
pub const MINIMIZADO: u8 = 1 << 1;
/// Tiene marco de ventana (cabecera, sombra). Sin este flag el objeto es solo
/// de cómputo: recibe requests del bus pero no se dibuja.
pub const CON_MARCO: u8 = 1 << 2;
/// Es la ventana activa (cabecera resaltada).
pub const ACTIVO: u8 = 1 << 3;

/// Botones de la cabecera de una ventana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotonCabecera {
    /// Minimizar/restaurar (el ícono cambia según el estado).
    Minimizar,
    /// Cerrar.
    Cerrar,
}

/// Transformación del objeto (capa 0), toda en Q64.64. La posición es el
/// CENTRO en pantalla (píxeles); rotación y escala giran/escalan alrededor de él.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transformacion {
    pub centro_x: Q64,
    pub centro_y: Q64,
    /// Profundidad de la escena: el de z más alta se dibuja encima (a igual z, el activo
    /// encima y después el orden del registro). Ver [`RegistroObjetos::iter`].
    pub z: Q64,
    pub rotacion: Cuaternion,
    /// Escala uniforme (1 = tamaño base).
    pub escala: Q64,
}

impl Transformacion {
    pub const fn en(centro_x: i32, centro_y: i32) -> Self {
        Self {
            centro_x: Q64::de_entero(centro_x as i64),
            centro_y: Q64::de_entero(centro_y as i64),
            z: Q64::CERO,
            rotacion: Cuaternion::IDENTIDAD,
            escala: Q64::UNO,
        }
    }

    /// ¿Hay rotación? (cuaternión distinto de la identidad).
    pub const fn rota(&self) -> bool {
        self.rotacion.rota()
    }

    /// El centro en píxeles enteros (redondeado).
    pub const fn centro_px(&self) -> (i32, i32) {
        (self.centro_x.redondear() as i32, self.centro_y.redondear() as i32)
    }

    /// La parte 2×2 local → pantalla (rotación × escala): `[a, b, c, d]` con
    /// pantalla = centro + (a·x + b·y, c·x + d·y).
    pub fn lineal(&self) -> [Q64; 4] {
        if !self.rota() {
            return [self.escala, Q64::CERO, Q64::CERO, self.escala];
        }
        let m = self.rotacion.matriz();
        [m[0][0] * self.escala, m[0][1] * self.escala, m[1][0] * self.escala, m[1][1] * self.escala]
    }

    /// ÚNICO paso a Q16.16, para los bucles por píxel (`dibujar_rigido`,
    /// `inversa_local`): la parte 2×2 de la rotación sola. Nada de esto se
    /// guarda ni sale del objeto (ver los principios: todo número es Q64).
    fn rotacion_q16(&self) -> [i64; 4] {
        if !self.rota() {
            return [ONE as i64, 0, 0, ONE as i64];
        }
        let m = self.rotacion.matriz();
        let a = |v: Q64| ((v.0 + (1 << 47)) >> 48) as i64;
        [a(m[0][0]), a(m[0][1]), a(m[1][0]), a(m[1][1])]
    }

    /// La escala en Q16.16, para los mismos bucles por píxel.
    const fn escala_q16(&self) -> i64 {
        ((self.escala.0 + (1 << 47)) >> 48) as i64
    }
}

/// El objeto universal del escritorio.
#[derive(Debug)]
pub struct ObjetoUniversal {
    pub id: u8,
    pub titulo: &'static str,
    /// Flags de cómputo (COMPUTO_LINEA, …) que usa la tabla de lógica.
    pub flags_computo: u32,
    estado: u8,
    /// Tamaño base, sin transformar.
    ancho: u32,
    alto: u32,
    /// Capa 0.
    transformacion: Transformacion,
    /// Capas 1..=CAPAS_CONTENIDO (índice = capa − 1): sus láminas en la reserva de contenido.
    laminas: [Option<Lamina>; CAPAS_CONTENIDO],
    /// Bit n = la matriz n cambió y todavía no se avisó por el bus (ids de
    /// `tabla_ids`: las celdas de contenido son de la matriz CONTENIDO).
    sucio: u8,
    /// Byte de activación: bit n = la matriz n está encendida (`tabla_ids`).
    /// El bit de control lo pone `activas()` según VISIBLE y CON_MARCO.
    activas: u8,
    /// Zona donde quedó pintado la última vez que se tomó su daño.
    pintado: Rect,
}

impl ObjetoUniversal {
    /// Alto de la cabecera del marco (barra generosa, la
    /// ventana es lo principal).
    pub const ALTO_CABECERA: u32 = 46;
    /// Radio de esquina del marco.
    pub const RADIO: u32 = 10;
    /// Lo que la sombra sobresale del marco (blur 16 + desplazamiento 4).
    pub const MARGEN_SOMBRA: u32 = 22;
    /// Diámetro de los botones redondos de la cabecera.
    const D_BOTON: u32 = 24;

    /// Objeto con marco de ventana, ocupando `rect` en pantalla.
    pub fn ventana(id: u8, rect: Rect, titulo: &'static str) -> Self {
        let mut o = Self::calculo(id);
        o.titulo = titulo;
        o.estado = VISIBLE | CON_MARCO;
        o.activas = tabla_ids::ACTIVAS_DISENO & SENALES;
        o.ancho = rect.w;
        o.alto = rect.h;
        o.transformacion = Transformacion::en(rect.x + (rect.w / 2) as i32, rect.y + (rect.h / 2) as i32);
        o.pintado = o.area();
        o
    }

    /// Objeto solo de cómputo: visible para el bus, sin marco ni dibujo.
    pub fn calculo(id: u8) -> Self {
        Self {
            id,
            titulo: "",
            flags_computo: 0,
            estado: VISIBLE,
            ancho: 0,
            alto: 0,
            transformacion: Transformacion::en(0, 0),
            laminas: [None; CAPAS_CONTENIDO],
            sucio: 0,
            activas: 0,
            pintado: Rect::new(0, 0, 0, 0),
        }
    }

    // ── Estado ───────────────────────────────────────────────────────

    pub const fn estado(&self) -> u8 {
        self.estado
    }
    pub const fn tiene(&self, flag: u8) -> bool {
        self.estado & flag != 0
    }
    pub const fn es_visible(&self) -> bool {
        self.tiene(VISIBLE)
    }
    pub const fn esta_minimizado(&self) -> bool {
        self.tiene(MINIMIZADO)
    }

    /// Cambia un flag de estado. Cambiar cómo se compone el objeto es un cambio
    /// de la capa 0 (la de transformación/composición). Minimizar o activar
    /// además cambia cómo se ve: se marcan las matrices que se dibujan.
    pub fn poner_estado(&mut self, flag: u8, activo: bool) {
        let nuevo = if activo { self.estado | flag } else { self.estado & !flag };
        if nuevo != self.estado {
            self.estado = nuevo;
            self.marcar(CAPA_TRANSFORMACION);
            // Activar cambia colores y sombra; minimizar cambia la forma entera.
            let afectadas: u8 = if flag & MINIMIZADO != 0 {
                SENALES & !(1 << matriz::TRANSFORMACION)
            } else if flag & ACTIVO != 0 {
                (1 << matriz::SOMBRA) | (1 << matriz::CONTENIDO) | (1 << matriz::RESALTADO)
            } else {
                0
            };
            for m in 1..N_MATRICES as u8 {
                if afectadas & self.activas & (1 << m) != 0 {
                    self.marcar(m);
                }
            }
        }
    }

    // ── Byte de activación (tabla de ids) ────────────────────────────

    /// 7 señales (una por matriz) + control: el control está si el objeto se
    /// dibuja (visible y con marco).
    pub const fn activas(&self) -> u8 {
        let control = if self.tiene(VISIBLE) && self.tiene(CON_MARCO) { CONTROL } else { 0 };
        (self.activas & SENALES) | control
    }

    /// Enciende o apaga la matriz `m` (el «ojo» de la capa). Avisa solo si cambió.
    pub fn encender(&mut self, m: u8, si: bool) {
        let nuevo = tabla_ids::con(self.activas, m, si);
        if nuevo != self.activas {
            self.activas = nuevo;
            self.marcar(m);
        }
    }

    pub fn cerrar(&mut self) { self.poner_estado(VISIBLE, false); }
    pub fn abrir(&mut self) { self.poner_estado(VISIBLE, true); }
    pub fn minimizar(&mut self) { self.poner_estado(MINIMIZADO, true); }
    pub fn restaurar(&mut self) { self.poner_estado(MINIMIZADO, false); }

    pub fn activar_flag(&mut self, flag: u32) { self.flags_computo |= flag; }
    pub fn desactivar_flag(&mut self, flag: u32) { self.flags_computo &= !flag; }
    pub const fn tiene_flag(&self, flag: u32) -> bool { self.flags_computo & flag != 0 }

    // ── Capa 0: transformación ───────────────────────────────────────

    pub const fn transformacion(&self) -> &Transformacion {
        &self.transformacion
    }

    pub fn mover(&mut self, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        self.transformacion.centro_x = self.transformacion.centro_x + Q64::de_entero(dx as i64);
        self.transformacion.centro_y = self.transformacion.centro_y + Q64::de_entero(dy as i64);
        self.marcar(CAPA_TRANSFORMACION);
    }

    /// La profundidad en la escena: el de z más alta se dibuja encima de los demás.
    pub fn poner_z(&mut self, z: Q64) {
        if z != self.transformacion.z {
            self.transformacion.z = z;
            self.marcar(CAPA_TRANSFORMACION);
        }
    }

    /// Rota `angulo` (radianes) alrededor del eje Z de la pantalla.
    /// Solo cambia el cuaternión: el contenido no se toca.
    pub fn rotar(&mut self, angulo: Q64) {
        self.rotar_eje(Vector3::new(Q64::CERO, Q64::CERO, Q64::UNO), angulo);
    }

    /// Rota alrededor de un eje cualquiera (no hace falta que sea unitario).
    pub fn rotar_eje(&mut self, eje: Vector3, angulo: Q64) {
        if angulo == Q64::CERO {
            return;
        }
        let dq = Cuaternion::desde_eje_angulo(eje, angulo);
        self.transformacion.rotacion = dq.por(&self.transformacion.rotacion).normalizado();
        self.marcar(CAPA_TRANSFORMACION);
    }

    /// Multiplica la escala, acotada a [1/8, 8]. Devuelve `false` si llegó al tope (la escala
    /// quedó en 1/8 u 8, no en la pedida): la app puede decirlo.
    pub fn escalar(&mut self, factor: Q64) -> bool {
        let pedida = self.transformacion.escala * factor;
        let e = pedida.clamp(Q64::de_fraccion(1, 8), Q64::de_entero(8));
        if e != self.transformacion.escala {
            self.transformacion.escala = e;
            self.marcar(CAPA_TRANSFORMACION);
        }
        e == pedida
    }

    // ── Capas 1..=N: contenido ───────────────────────────────────────

    /// Crea (o rehace) la capa de contenido `capa` (1..=CAPAS_CONTENIDO) con `ancho` × `alto`
    /// celdas transparentes, tomadas de la reserva `c`. Si ya tenía una, la devuelve antes.
    pub fn crear_capa(&mut self, c: &mut Contenido, capa: u8, ancho: u32, alto: u32) -> Result<(), ErrorContenido> {
        let i = indice_capa(capa).ok_or(ErrorContenido::Capa)?;
        if let Some(vieja) = self.laminas[i].take() {
            c.soltar(vieja);
        }
        self.laminas[i] = Some(c.tomar(ancho, alto)?);
        self.marcar(matriz::CONTENIDO);
        Ok(())
    }

    /// Quita la capa `capa` y devuelve sus bloques a la reserva.
    pub fn quitar_capa(&mut self, c: &mut Contenido, capa: u8) {
        if let Some(l) = indice_capa(capa).and_then(|i| self.laminas[i].take()) {
            c.soltar(l);
            self.marcar(matriz::CONTENIDO);
        }
    }

    /// Devuelve todas sus capas a la reserva (al cerrar el objeto).
    pub fn soltar_capas(&mut self, c: &mut Contenido) {
        for capa in 1..=CAPAS_CONTENIDO as u8 {
            self.quitar_capa(c, capa);
        }
    }

    /// La lámina de la capa `capa` (su tamaño), si existe.
    pub fn lamina(&self, capa: u8) -> Option<Lamina> {
        indice_capa(capa).and_then(|i| self.laminas[i])
    }

    /// Las celdas de la capa `capa` (por filas), si existe.
    pub fn capa<'c>(&self, c: &'c Contenido, capa: u8) -> Option<&'c [u32]> {
        self.lamina(capa).map(|l| c.celdas(&l))
    }

    /// Escribe una celda. Solo marca la capa si el valor cambió.
    pub fn poner_celda(&mut self, c: &mut Contenido, capa: u8, x: u32, y: u32, color: u32) {
        let Some(l) = self.lamina(capa) else { return };
        if x >= l.ancho as u32 || y >= l.alto as u32 {
            return;
        }
        let m = c.celdas_mut(&l);
        let i = (y * l.ancho as u32 + x) as usize;
        if m[i] != color {
            m[i] = color;
            self.marcar(matriz::CONTENIDO);
        }
    }

    /// Llena toda la capa. Solo marca la capa si algo cambió.
    pub fn llenar_capa(&mut self, c: &mut Contenido, capa: u8, color: u32) {
        let Some(l) = self.lamina(capa) else { return };
        let m = c.celdas_mut(&l);
        if m.iter().any(|&p| p != color) {
            m.fill(color);
            self.marcar(matriz::CONTENIDO);
        }
    }

    // ── Cambios (flags) ──────────────────────────────────────────────

    fn marcar(&mut self, capa: u8) {
        self.sucio |= 1 << capa;
    }

    /// Bits de capas cambiadas sin avisar todavía (bit n = capa n).
    pub const fn cambios(&self) -> u8 {
        self.sucio
    }

    /// Devuelve y limpia los bits de capas cambiadas.
    pub fn tomar_cambios(&mut self) -> u8 {
        core::mem::take(&mut self.sucio)
    }

    /// Vuelve a marcar capas que no se pudieron avisar (el bus estaba lleno):
    /// quedan para la vuelta siguiente.
    pub fn devolver_cambios(&mut self, bits: u8) {
        self.sucio |= bits;
    }

    /// Zona a repintar por un cambio: (donde estaba, donde está ahora).
    /// Rellenar la vieja con el fondo y redibujar ambas borra lo anterior y
    /// pinta lo nuevo. Después de llamarla, "donde estaba" pasa a ser "ahora".
    pub fn tomar_danio(&mut self) -> (Rect, Rect) {
        let ahora = self.area();
        let antes = core::mem::replace(&mut self.pintado, ahora);
        (antes, ahora)
    }

    // ── Geometría en pantalla ────────────────────────────────────────

    /// Caja en pantalla del objeto transformado (rect girado → su caja).
    pub fn rect_pantalla(&self) -> Rect {
        let (w, h) = (self.ancho as i32, self.alto as i32);
        let t = &self.transformacion;
        if w == 0 || h == 0 {
            let (cx, cy) = t.centro_px();
            return Rect::new(cx, cy, 0, 0);
        }
        let (x0, y0) = (-(w / 2), -(h / 2));
        let (x1, y1) = (w - w / 2, h - h / 2);
        let [a, b, c, d] = t.lineal();
        let mut min = (Q64::MAX, Q64::MAX);
        let mut max = (Q64::MIN, Q64::MIN);
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
            let (x, y) = (Q64::de_entero(x as i64), Q64::de_entero(y as i64));
            let (px, py) = (t.centro_x + a * x + b * y, t.centro_y + c * x + d * y);
            min = (min.0.min(px), min.1.min(py));
            max = (max.0.max(px), max.1.max(py));
        }
        // Piso para el mínimo, techo para el máximo (→ píxeles).
        let piso = |v: Q64| (v.0 >> 64) as i32;
        let techo = |v: Q64| ((v.0 + ((1i128 << 64) - 1)) >> 64) as i32;
        let (ax, ay) = (piso(min.0), piso(min.1));
        let (bx, by) = (techo(max.0), techo(max.1));
        Rect::new(ax, ay, (bx - ax).max(0) as u32, (by - ay).max(0) as u32)
    }

    /// Rect del marco tal como se dibuja (minimizado: solo la cabecera).
    pub fn rect_marco(&self) -> Rect {
        let r = self.rect_pantalla();
        if self.esta_minimizado() {
            Rect::new(r.x, r.y, r.w, Self::ALTO_CABECERA)
        } else {
            r
        }
    }

    /// Todo lo que el objeto pinta (marco + sombra). Vacío si no se dibuja.
    pub fn area(&self) -> Rect {
        if !self.tiene(VISIBLE) || !self.tiene(CON_MARCO) {
            return Rect::new(0, 0, 0, 0);
        }
        self.rect_marco().outset(Self::MARGEN_SOMBRA)
    }

    /// Centro en pantalla.
    pub const fn centro(&self) -> Point2D {
        let (x, y) = self.transformacion.centro_px();
        Point2D::new(x, y)
    }

    /// El cuaternión de la capa 0 (proyecciones en tests y demos).
    pub const fn rotacion(&self) -> Cuaternion {
        self.transformacion.rotacion
    }

    /// Punto de pantalla → coordenadas LOCALES (píxeles de la matriz base,
    /// origen en la esquina superior izquierda del marco). Aplica la inversa
    /// de la rotación (parte 2×2 del cuaternión) y de la escala, así que sirve
    /// igual para ventanas giradas, ampliadas y quietas: la capa 0 manda y el
    /// contenido no se entera. `None` si el objeto no se dibuja o el plano
    /// queda de canto (sin área visible).
    pub fn local_de(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        if !self.tiene(VISIBLE) || !self.tiene(CON_MARCO) || self.ancho == 0 || self.alto == 0 {
            return None;
        }
        let (s00, s01, s10, s11) = inversa_local(&self.transformacion)?;
        let (cx, cy) = self.transformacion.centro_px();
        let dx = (x - cx) as i64;
        let dy = (y - cy) as i64;
        let lx = s00 * dx + s01 * dy;
        let ly = s10 * dx + s11 * dy;
        Some((
            (redondear_q(lx) + self.ancho as i64 / 2) as i32,
            (redondear_q(ly) + self.alto as i64 / 2) as i32,
        ))
    }

    /// ¿El punto cae sobre el objeto (para clics)? Con la forma real del marco
    /// (rect redondeado en locales), no con la caja envolvente: una ventana
    /// girada 45° no se clickea en las esquinas muertas de su caja.
    pub fn contiene(&self, x: i32, y: i32) -> bool {
        let Some((u, v)) = self.local_de(x, y) else { return false };
        GeomLocal::de(self).en_forma(u as i64, v as i64)
    }

    /// Botón de la cabecera bajo el punto de pantalla, o `None`.
    pub fn boton_en(&self, x: i32, y: i32) -> Option<BotonCabecera> {
        let (u, v) = self.local_de(x, y)?;
        GeomLocal::de(self).boton_en(u as i64, v as i64)
    }

    /// ¿El punto cae en la cabecera (la zona que arrastra la ventana)?
    pub fn sobre_cabecera(&self, x: i32, y: i32) -> bool {
        let Some((u, v)) = self.local_de(x, y) else { return false };
        GeomLocal::de(self).en_cabecera(u as i64, v as i64)
    }

    /// Rects de los botones de la cabecera: (minimizar, cerrar).
    pub fn rects_controles(&self) -> (Rect, Rect) {
        Self::controles_en(self.rect_pantalla())
    }

    /// Botones de la cabecera de un marco en `r`: (minimizar, cerrar).
    fn controles_en(r: Rect) -> (Rect, Rect) {
        Self::controles_escala(r, ONE as i64)
    }

    /// Los botones con el marco dibujado a `marco` veces (Q16.16).
    fn controles_escala(r: Rect, marco: i64) -> (Rect, Rect) {
        let d = px_marco(Self::D_BOTON, marco) as i32;
        let m = (px_marco(Self::ALTO_CABECERA, marco) as i32 - d) / 2;
        let cerrar = Rect::new(r.x + r.w as i32 - m - d, r.y + m, d as u32, d as u32);
        let minim = Rect::new(cerrar.x - d - px_marco(8, marco) as i32, r.y + m, d as u32, d as u32);
        (minim, cerrar)
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    /// Dibuja el objeto: sombra, cabecera con título, botones y las capas de
    /// contenido (1 abajo … N arriba) puestas según la transformación.
    ///
    /// Sin rotación el camino alineado estampa todo recto (el que el usuario
    /// ya probó); con rotación, el cuerpo rígido mapea cada píxel de pantalla
    /// de vuelta a coordenadas locales. La transformación de la capa 0 decide.
    pub fn dibujar(&self, s: &Surface, p: &Paleta, c: &Contenido) {
        if !self.tiene(VISIBLE) || !self.tiene(CON_MARCO) {
            return;
        }
        // Nada que hacer si el recorte activo no toca al objeto.
        if self.area().intersect(&s.bounds()).is_none() {
            return;
        }
        if self.transformacion.rota() {
            self.dibujar_rigido(s, p, c);
        } else {
            self.dibujar_alineado(s, p, c);
        }
    }

    /// Camino alineado (sin rotación): sombra + marco con `pintar_estilo`,
    /// estampas de celdas contiguas, título e íconos rectos. Intacto a propósito.
    fn dibujar_alineado(&self, s: &Surface, p: &Paleta, c: &Contenido) {
        self.pintar_partes(s, p, self.rect_marco(), self.transformacion.escala_q16(), ONE as i64, Partes::TODAS, c);
    }

    /// Lo que pinta la matriz `m` de la tabla de ids, recto, con el marco en `r` (para la capa
    /// del compositor, que pone la transformación). `densidad`: cuántos píxeles de la capa por
    /// píxel base (1 = tamaño base; más, cuando la ventana se agrandó mucho: todo se dibuja más
    /// grande y nítido, no estirado). La transformación (0) no pinta nada.
    pub fn rasterizar(&self, m: u8, s: &Surface, r: Rect, densidad: Q64, p: &Paleta, c: &Contenido) {
        let partes = match m {
            matriz::SOMBRA => Partes::SOMBRA,
            matriz::CONTENIDO => Partes::CONTENIDO,
            matriz::BORDE => Partes::BORDE,
            matriz::RESALTADO => Partes::RESALTADO,
            matriz::BRILLO => Partes::BRILLO,
            _ => return,
        };
        let d = ((densidad.0 + (1 << 47)) >> 48) as i64;
        let d = d.max(1);
        let r = if self.esta_minimizado() { Rect::new(r.x, r.y, r.w, px_marco(Self::ALTO_CABECERA, d).min(r.h)) } else { r };
        self.pintar_partes(s, p, r, d, d, partes, c);
    }

    /// Lo que la matriz `m` pinta fuera del marco (a tamaño base: a otra densidad, por ella).
    pub const fn margen(&self, m: u8) -> u32 {
        if m == matriz::SOMBRA { Self::MARGEN_SOMBRA } else { 2 }
    }

    /// Tamaño base que se dibuja (minimizado: solo la cabecera).
    pub const fn tamano_dibujado(&self) -> (u32, u32) {
        if self.esta_minimizado() { (self.ancho, Self::ALTO_CABECERA) } else { (self.ancho, self.alto) }
    }

    /// La parte 2×2 de la transformación (rotación × escala, local →
    /// pantalla) y el centro, en Q64: lo que necesita el compositor.
    pub fn afin_2d(&self) -> (Q64, Q64, [Q64; 4]) {
        let t = &self.transformacion;
        (t.centro_x, t.centro_y, t.lineal())
    }

    /// Pinta las partes pedidas con el marco en `r`. `escala` (Q16.16) decide el tamaño de las
    /// celdas de contenido; `marco` (Q16.16), el de lo demás: cabecera, radios, sombra, título y
    /// botones (1 en el dibujo directo, que queda como siempre; la densidad en la capa del
    /// compositor).
    #[allow(clippy::too_many_arguments)]
    fn pintar_partes(&self, s: &Surface, p: &Paleta, r: Rect, escala: i64, marco: i64, partes: Partes, c: &Contenido) {
        let px = |v: u32| px_marco(v, marco);
        let radio = px(Self::RADIO);
        let activa = self.tiene(ACTIVO);
        let negro = Rgb::new(0, 0, 0);
        let blanco = Rgb::new(255, 255, 255);
        let cabecera = if activa { p.cabecera } else { p.cabecera_inactiva };
        let texto = if activa { p.texto } else { p.texto_tenue };
        let borde = if p.oscura { mezclar(blanco, p.fondo, 22) } else { mezclar(negro, p.fondo, 34) };
        let hc = px(Self::ALTO_CABECERA).min(r.h);

        // 1. Sombra + forma con color de cabecera + borde. Todo junto, como
        //    siempre, cuando se pide todo; por separado para las capas.
        let alfa_sombra: u8 = match (activa, p.oscura) {
            (true, true) => 160, (true, false) => 80, (false, true) => 90, (false, false) => 40,
        };
        let sombra = Capa::Sombra { dx: 0, dy: px(if activa { 4 } else { 2 }).min(127) as i8, blur: px(if activa { 16 } else { 8 }).min(255) as u8, spread: 0, color: negro, alpha: alfa_sombra };
        let relleno = Capa::Relleno(Pintura::Solido(cabecera));
        let contorno = Capa::Borde { grosor: px(1).clamp(1, 255) as u8, pintura: Pintura::Solido(borde), lado: Lado::Dentro };
        if partes == Partes::TODAS {
            let forma = Estilo::vacio().con(sombra, NORMAL).con(relleno, NORMAL).con(contorno, NORMAL);
            s.pintar_estilo(r, radio, &forma, NORMAL);
        } else {
            for (parte, capa) in [(Partes::SOMBRA, sombra), (Partes::CONTENIDO, relleno)] {
                if partes.tiene(parte) {
                    s.pintar_estilo(r, radio, &Estilo::vacio().con(capa, NORMAL), NORMAL);
                }
            }
        }
        let minimizado = self.esta_minimizado();
        if partes.tiene(Partes::CONTENIDO) {
            // 2. Cuerpo: redondeado solo abajo. La unión con la cabecera queda
            //    RECTA: la banda superior cuadrada tapa las curvas superiores
            //    (si no, el cuerpo pincha contra la cabecera en las esquinas).
            let uno = px(1).max(1);
            if !minimizado && r.h > hc + uno {
                let cuerpo = Rect::new(r.x + uno as i32, r.y + hc as i32, r.w.saturating_sub(2 * uno), r.h - hc - uno);
                let relleno = Estilo::vacio().con(Capa::Relleno(Pintura::Solido(p.vista)), NORMAL);
                s.pintar_estilo(cuerpo, radio.saturating_sub(uno), &relleno, NORMAL);
                s.fill_rect(Rect::new(cuerpo.x, cuerpo.y, cuerpo.w, radio.min(cuerpo.h)), p.vista);
                s.fill_rect(Rect::new(r.x + uno as i32, r.y + hc as i32 - uno as i32, r.w.saturating_sub(2 * uno), uno), p.borde());
            }

            // 3. Título centrado (negrita simulada).
            let (bmin, bcer) = Self::controles_escala(r, marco);
            let negrita = Fuente { alto: px(Fuente::NEGRITA.alto), ..Fuente::NEGRITA };
            let w_titulo = ancho_texto_con(self.titulo, &negrita) as i32;
            let tx = (r.x + (r.w as i32 - w_titulo) / 2).min(bmin.x - px(8) as i32 - w_titulo).max(r.x + px(10) as i32);
            let ty = r.y + (hc as i32 - px(alto_texto()) as i32) / 2;
            dibujar_texto_con(s, tx, ty, self.titulo, &negrita, texto);

            // 4. Botones redondos: minimizar/restaurar y cerrar.
            let fondo_boton = Estilo::vacio().con(Capa::Relleno(Pintura::Solido(mezclar(p.texto, cabecera, 26))), NORMAL);
            let li = px(14);
            let off = (bmin.w - li) as i32 / 2;
            s.pintar_estilo(bmin, bmin.w / 2, &fondo_boton, NORMAL);
            let ic_min = if minimizado { Icono::Restaurar } else { Icono::Minimizar };
            ic_min.dibujar(s, bmin.x + off, bmin.y + off, li, texto);
            s.pintar_estilo(bcer, bcer.w / 2, &fondo_boton, NORMAL);
            Icono::Cerrar.dibujar(s, bcer.x + off, bcer.y + off, li, texto);

            if !minimizado {
                self.dibujar_contenido(s, r, hc, escala, marco, c);
            }
        }
        if partes != Partes::TODAS && partes.tiene(Partes::BORDE) {
            s.pintar_estilo(r, radio, &Estilo::vacio().con(contorno, NORMAL), NORMAL);
        }
        // 5. Resaltado: la ventana activa con un contorno del color de acento.
        if partes.tiene(Partes::RESALTADO) && partes != Partes::TODAS && activa {
            let aro = Capa::Borde { grosor: px(2).clamp(1, 255) as u8, pintura: Pintura::Solido(p.acento), lado: Lado::Dentro };
            s.pintar_estilo(r, radio, &Estilo::vacio().con(aro, NORMAL), NORMAL);
        }
        // 6. Brillo: un reflejo suave arriba de la cabecera.
        if partes.tiene(Partes::BRILLO) && partes != Partes::TODAS {
            let alto = (hc / 2) as i32;
            for k in 0..alto {
                let a = (28 * (alto - k) / alto.max(1)) as u8;
                let y = r.y + px(2) as i32 + k;
                let x0 = r.x + radio as i32 / 2 + if k < 3 { 3 - k } else { 0 };
                let x1 = r.right() as i32 - radio as i32 / 2 - if k < 3 { 3 - k } else { 0 };
                for x in x0..x1 {
                    s.blend_pixel(x, y, blanco, a);
                }
            }
        }
    }

    /// Capas de contenido, camino alineado: cada celda se estampa recta según
    /// la transformación (la matriz no se modifica nunca), contiguas por
    /// construcción. Recortado al área de cliente. Con rotación el dibujo va
    /// por [`ObjetoUniversal::dibujar_rigido`], que muestrea las celdas con el
    /// mapeo inverso (estampar cuadrados girados deja agujeros).
    fn dibujar_contenido(&self, s: &Surface, r: Rect, hc: u32, escala: i64, marco: i64, ct: &Contenido) {
        let uno = px_marco(1, marco).max(1);
        let medio_radio = px_marco(Self::RADIO, marco) / 2;
        let cliente = Rect::new(
            r.x + uno as i32,
            r.y + hc as i32,
            r.w.saturating_sub(2 * uno),
            r.h.saturating_sub(hc + medio_radio),
        );
        if cliente.is_empty() {
            return;
        }
        let sc = s.con_recorte(cliente);
        if sc.bounds().is_empty() {
            return;
        }
        // Tamaño del cliente con el tamaño base escalado (sin girar).
        let esc = escala;
        let cw = ((self.ancho as i64 * esc) >> 16) - 2 * uno as i64;
        let ch = ((self.alto as i64 * esc) >> 16) - hc as i64 - medio_radio as i64;
        let c = cliente.centro();
        let color = |px: u32| Rgb::new((px >> 16) as u8, (px >> 8) as u8, px as u8);

        for n in 1..=CAPAS_CONTENIDO as u8 {
            let (Some(l), Some(m)) = (self.lamina(n), self.capa(ct, n)) else { continue };
            // Cada capa llena el cliente con su propia resolución (celdas cuadradas).
            let (aw, ah) = (l.ancho as i32, l.alto as i32);
            let celda = (cw / aw as i64).min(ch / ah as i64).max(1) as i32;
            let (lw, lh) = (aw * celda, ah * celda);
            for fy in 0..ah {
                for fx in 0..aw {
                    let px = m[(fy * aw + fx) as usize];
                    if px == 0 {
                        continue;
                    }
                    let lx = fx * celda - lw / 2;
                    let ly = fy * celda - lh / 2;
                    sc.fill_rect(Rect::new(c.x + lx, c.y + ly, celda as u32, celda as u32), color(px));
                }
            }
        }
    }

    /// Dibuja la ventana girada como CUERPO RÍGIDO: un solo pase por los
    /// píxeles de su caja en pantalla con mapeo inverso a coordenadas locales
    /// (píxeles de la matriz base). Toda la geometría —marco, cabecera,
    /// botones, título y bloque de contenido— vive en locales, así que rotar
    /// cambia la orientación y jamás el tamaño; escalar agranda el conjunto
    /// completo (la escala viaja en el mapeo local↔pantalla, no en la
    /// geometría, y la rotación no la toca).
    ///
    /// Sombra y bordes suavizados replican `pintar_estilo`: SDF en 1/16 px de
    /// PANTALLA (la distancia local se multiplica por la escala) y la misma
    /// curva `lut_sombra((sdf + blur/2)·255/blur)` para la sombra.
    fn dibujar_rigido(&self, s: &Surface, p: &Paleta, ct: &Contenido) {
        let g = GeomLocal::de(self);
        // Cada capa de contenido: su celda (píxeles base) y su bloque, centrado en el cliente.
        let mut bloques: [Option<BloqueCapa>; CAPAS_CONTENIDO] = [None; CAPAS_CONTENIDO];
        for (i, b) in bloques.iter_mut().enumerate() {
            if let Some(l) = self.lamina(i as u8 + 1) {
                let (aw, ah) = (l.ancho as i64, l.alto as i64);
                let celda = (g.cw / aw).min(g.ch / ah).max(1);
                let (lw, lh) = (aw * celda, ah * celda);
                let (u0, v0) = (1 + (g.cw - lw) / 2, g.hc + (g.ch - lh) / 2);
                *b = Some(BloqueCapa { celda, ancho: aw, u0, v0, u1: (u0 + lw).min(g.w - 1), v1: (v0 + lh).min(g.hc + g.ch), u0c: u0.max(1), v0c: v0.max(g.hc) });
            }
        }
        if g.w == 0 || g.h == 0 {
            return;
        }
        let t = &self.transformacion;
        let Some((s00, s01, s10, s11)) = inversa_local(t) else { return };
        let escala = t.escala_q16();
        let minimizado = self.esta_minimizado();

        // Colores, idénticos al camino alineado.
        let activa = self.tiene(ACTIVO);
        let negro = Rgb::new(0, 0, 0);
        let blanco = Rgb::new(255, 255, 255);
        let cabecera = if activa { p.cabecera } else { p.cabecera_inactiva };
        let texto = if activa { p.texto } else { p.texto_tenue };
        let borde_c = if p.oscura { mezclar(blanco, p.fondo, 22) } else { mezclar(negro, p.fondo, 34) };
        let boton_fondo = mezclar(p.texto, cabecera, 26);
        let (dy_sombra, blur_sombra, alfa_sombra) = (
            if activa { 4i64 } else { 2 },
            if activa { 16i64 } else { 8 },
            match (activa, p.oscura) {
                (true, true) => 160, (true, false) => 80,
                (false, true) => 90, (false, false) => 40,
            },
        );
        // Desplazamiento de la sombra en locales: la primera fila de la
        // inversa aplicada al vector (0, dy) de pantalla (Q16.16 de base).
        let oxq = s01 * dy_sombra;
        let oyq = s11 * dy_sombra;

        // Título e íconos: rasterizados rectos en buffers de stack (la fuente
        // y los íconos solo saben pintar alineado) y muestreados por píxel con
        // su cobertura (canal verde del buffer, blanco sobre negro).
        const TIT_LADO: usize = 128;
        const TIT_ALTO: usize = 24;
        const ICO_LADO: usize = 14;
        let mut tbuf = [0u32; TIT_LADO * TIT_ALTO];
        let mut ibmin = [0u32; ICO_LADO * ICO_LADO];
        let mut ibcer = [0u32; ICO_LADO * ICO_LADO];
        let tw = ancho_texto_con(self.titulo, &Fuente::NEGRITA).min(TIT_LADO as u32) as i64;
        let th = (alto_texto() as i64).min(TIT_ALTO as i64);
        if tw > 0 && th > 0 {
            let ts = unsafe {
                Surface::new(tbuf.as_mut_ptr(), TIT_LADO as u32, TIT_ALTO as u32, TIT_LADO as u32, 16, 8, 0)
            };
            dibujar_texto_con(&ts, 0, 0, self.titulo, &Fuente::NEGRITA, blanco);
        }
        let li = 14i64;
        let ic_min = if minimizado { Icono::Restaurar } else { Icono::Minimizar };
        let smin = unsafe {
            Surface::new(ibmin.as_mut_ptr(), ICO_LADO as u32, ICO_LADO as u32, ICO_LADO as u32, 16, 8, 0)
        };
        ic_min.dibujar(&smin, 0, 0, li as u32, blanco);
        let scer = unsafe {
            Surface::new(ibcer.as_mut_ptr(), ICO_LADO as u32, ICO_LADO as u32, ICO_LADO as u32, 16, 8, 0)
        };
        Icono::Cerrar.dibujar(&scer, 0, 0, li as u32, blanco);

        // Posición local del título (centrado, a la izquierda de los botones)
        // y del bloque de contenido, acotado al cliente como en el alineado.
        let tu = (((g.w - tw) / 2).min(g.minim_u - 8 - tw)).max(10);
        let tv = (g.hc - th) / 2;
        let bloque_ok = g.cw > 0 && g.ch > 0;
        let cuerpo_ok = !minimizado && g.h > g.hc + 1;
        let botones_ok = g.hc >= g.d;
        let rad = g.d / 2;
        let cv = g.bm + rad;
        let off = (g.d - li) / 2;

        // Caja a barrer: todo lo que pinta el objeto, contra el recorte vivo.
        let Some(zona) = self.area().intersect(&s.bounds()) else { return };
        let (x0, y0) = (zona.x as i64, zona.y as i64);
        let (x1, y1) = (x0 + zona.w as i64, y0 + zona.h as i64);
        // Locales Q16.16 del primer píxel de cada fila (origen en la esquina
        // superior izquierda del marco) más media muestra: el SDF de render
        // mide desde el centro del píxel.
        let w2q = (g.w / 2) << 16;
        let h2q = (g.h / 2) << 16;
        let cx0 = (s00 + s01) / 2;
        let cy0 = (s10 + s11) / 2;
        let (cxi, cyi) = (t.centro_px().0 as i64, t.centro_px().1 as i64);

        for py in y0..y1 {
            let dy = py - cyi;
            let dx0 = x0 - cxi;
            let mut ux = s00 * dx0 + s01 * dy + w2q + cx0;
            let mut uy = s10 * dx0 + s11 * dy + h2q + cy0;
            for pxx in x0..x1 {
                // Forma del marco en 1/16 px de pantalla.
                let s16w = sdf16_local(ux, uy, 0, 0, g.w, g.hs, g.r, escala);
                if s16w > -16 {
                    // Sombra: la misma forma desplazada (0, dy) en pantalla,
                    // con la curva exacta de `pintar_estilo`.
                    let s16s = sdf16_local(ux - oxq, uy - oyq, 0, 0, g.w, g.hs, g.r, escala);
                    let t2 = ((((s16s >> 4) + (blur_sombra / 2) as i32).max(0) * 255)
                        / blur_sombra as i32)
                        .min(255) as u32;
                    let a = ((lut_sombra(t2) as u32 * alfa_sombra as u32) / 255) as u8;
                    if a > 0 {
                        s.blend_pixel(pxx as i32, py as i32, negro, a);
                    }
                }
                let aw = cobertura16(s16w);
                if aw > 0 {
                    // Relleno del marco (color de cabecera) + anillo de borde.
                    s.blend_pixel(pxx as i32, py as i32, cabecera, aw);
                    let a_in = cobertura16(sdf16_local(
                        ux, uy, 1, 1, g.w - 2, g.hs - 2, (g.r - 1).max(0), escala,
                    ));
                    let ab = aw.saturating_sub(a_in);
                    if ab > 0 {
                        s.blend_pixel(pxx as i32, py as i32, borde_c, ab);
                    }
                    // Locales enteros para el título, botones y bloque.
                    let ui = (ux + 0x8000) >> 16;
                    let vi = (uy + 0x8000) >> 16;
                    if cuerpo_ok && vi == g.hc - 1 && ui >= 1 && ui < g.w - 1 {
                        // Línea separadora cabecera/cuerpo (sólida, como el
                        // fill_rect del camino alineado).
                        s.set_pixel(pxx as i32, py as i32, p.borde());
                    } else if cuerpo_ok && vi >= g.hc {
                        // Cuerpo: rect (1, hc, w−2, h−hc−1) redondeado solo
                        // abajo. La unión con la cabecera queda RECTA: banda
                        // superior de radio 0 (min de SDF = unión) tapa las
                        // curvas superiores, igual que el camino alineado.
                        let s16b = sdf16_local(ux, uy, 1, g.hc, g.w - 2, g.h - g.hc - 1, g.r - 1, escala);
                        let banda = g.r.min(g.h - g.hc - 1);
                        let s16t = sdf16_local(ux, uy, 1, g.hc, g.w - 2, banda, 0, escala);
                        let s16b = s16b.min(s16t);
                        let abd = cobertura16(s16b);
                        if abd > 0 {
                            s.blend_pixel(pxx as i32, py as i32, p.vista, abd);
                        }
                        if bloque_ok {
                            // Celda dueña del píxel: gana la capa más alta que lo cubre.
                            for n in (1..=CAPAS_CONTENIDO as u8).rev() {
                                let Some(b) = bloques[n as usize - 1] else { continue };
                                if ui < b.u0c || ui >= b.u1 || vi < b.v0c || vi >= b.v1 {
                                    continue;
                                }
                                let Some(m) = self.capa(ct, n) else { continue };
                                let idx = (((vi - b.v0) / b.celda) * b.ancho + (ui - b.u0) / b.celda) as usize;
                                let px = m[idx];
                                if px != 0 {
                                    s.set_pixel(pxx as i32, py as i32, Rgb::new((px >> 16) as u8, (px >> 8) as u8, px as u8));
                                    break;
                                }
                            }
                        }
                    }
                    // Título: cobertura del glifo por canal verde.
                    if ui >= tu && ui < tu + tw && vi >= tv && vi < tv + th {
                        let cov = ((tbuf[((vi - tv) * TIT_LADO as i64 + (ui - tu)) as usize]
                            >> 8) & 0xFF) as u8;
                        if cov > 0 {
                            s.blend_pixel(pxx as i32, py as i32, texto, cov);
                        }
                    }
                    // Botones redondos de la cabecera con su ícono.
                    if botones_ok && vi >= g.bm && vi < g.bm + g.d {
                        let dvb = vi - cv;
                        if dvb.abs() <= rad + 1 {
                            let duc = ui - (g.cerra_u + rad);
                            let dum = ui - (g.minim_u + rad);
                            let dc = duc * duc + dvb * dvb;
                            let dm = dum * dum + dvb * dvb;
                            let lim = (rad + 1) * (rad + 1);
                            if dc <= lim || dm <= lim {
                                let (u0, ib) = if dc <= dm { (g.cerra_u, &ibcer) } else { (g.minim_u, &ibmin) };
                                let dist = isqrt64(dc.min(dm).max(0) as u64) as i64;
                                let acov = cobertura16(((dist - rad) * 16) as i32);
                                if acov > 0 {
                                    s.blend_pixel(pxx as i32, py as i32, boton_fondo, acov);
                                    let iu = ui - (u0 + off);
                                    let iv = vi - (g.bm + off);
                                    if iu >= 0 && iu < li && iv >= 0 && iv < li {
                                        let icov =
                                            ((ib[(iv * ICO_LADO as i64 + iu) as usize] >> 8) & 0xFF) as u8;
                                        if icov > 0 {
                                            s.blend_pixel(pxx as i32, py as i32, texto, icov);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                ux += s00;
                uy += s10;
            }
        }
    }
}

// ── Geometría local compartida (dibujo rígido + hit-testing) ─────────

/// Medidas del marco en píxeles de la MATRIZ BASE. La capa 0 mueve, rota y
/// escala el conjunto completo: estas medidas no se enteran de la rotación
/// (cuerpo rígido) y de la escala solo a través del mapeo local↔pantalla.
/// El dibujo rígido y el hit-testing usan las mismas cifras.
struct GeomLocal {
    /// Ancho y alto base del marco.
    w: i64,
    h: i64,
    /// Alto efectivo de la cabecera.
    hc: i64,
    /// Alto de la forma completa (solo la cabecera si está minimizada).
    hs: i64,
    /// Radio de esquina del marco.
    r: i64,
    /// Botones: diámetro, margen vertical y borde izquierdo de cada uno.
    d: i64,
    bm: i64,
    minim_u: i64,
    cerra_u: i64,
    /// Tamaño del cliente (para acotar el bloque como el camino alineado).
    cw: i64,
    ch: i64,
}

/// El bloque de una capa de contenido en el dibujo girado (píxeles base): celda, ancho en
/// celdas, origen (u0, v0), fin (u1, v1) y el origen acotado al cliente (u0c, v0c).
#[derive(Copy, Clone)]
struct BloqueCapa {
    celda: i64,
    ancho: i64,
    u0: i64,
    v0: i64,
    u1: i64,
    v1: i64,
    u0c: i64,
    v0c: i64,
}

impl GeomLocal {
    fn de(o: &ObjetoUniversal) -> Self {
        let (w, h) = (o.ancho as i64, o.alto as i64);
        let hc = (ObjetoUniversal::ALTO_CABECERA as i64).min(h);
        let hs = if o.esta_minimizado() { hc } else { h };
        let r = ObjetoUniversal::RADIO as i64;
        let d = ObjetoUniversal::D_BOTON as i64;
        let bm = (hc - d) / 2;
        let cerra_u = w - bm - d;
        let minim_u = cerra_u - d - 8;
        let cw = w - 2;
        let ch = h - hc - (ObjetoUniversal::RADIO / 2) as i64;
        Self { w, h, hc, hs, r, d, bm, minim_u, cerra_u, cw, ch }
    }

    /// Distancias (≥ 0) a los lados del rect interior de un rect redondeado de
    /// esquina `r`: dentro de la forma ⇔ du² + dv² ≤ r².
    fn bordes(u: i64, v: i64, w: i64, h: i64, r: i64) -> (i64, i64) {
        ((r - u).max(u - (w - r)).max(0), (r - v).max(v - (h - r)).max(0))
    }

    /// ¿(u, v) cae dentro de la forma del marco?
    fn en_forma(&self, u: i64, v: i64) -> bool {
        if u < 0 || v < 0 || u >= self.w || v >= self.hs {
            return false;
        }
        let (du, dv) = Self::bordes(u, v, self.w, self.hs, self.r);
        du * du + dv * dv <= self.r * self.r
    }

    /// ¿(u, v) cae en la cabecera (dentro de la forma)?
    fn en_cabecera(&self, u: i64, v: i64) -> bool {
        v >= 0 && v < self.hc && self.en_forma(u, v)
    }

    /// Botón bajo el punto local: círculos de diámetro `d` en la cabecera.
    fn boton_en(&self, u: i64, v: i64) -> Option<BotonCabecera> {
        if self.hc < self.d || v < 0 || v >= self.hc {
            return None;
        }
        let rad = self.d / 2;
        let cv = self.bm + rad;
        if (v - cv).abs() > rad {
            return None;
        }
        if (u - self.cerra_u - rad) * (u - self.cerra_u - rad) + (v - cv) * (v - cv) <= rad * rad {
            return Some(BotonCabecera::Cerrar);
        }
        if (u - self.minim_u - rad) * (u - self.minim_u - rad) + (v - cv) * (v - cv) <= rad * rad {
            return Some(BotonCabecera::Minimizar);
        }
        None
    }
}

/// Inversa de la parte 2×2 de la rotación combinada con 1/escala, en Q16.16:
/// `local = (s00·dx + s01·dy, s10·dx + s11·dy)` con (dx, dy) = píxel − centro,
/// en píxeles de la matriz base. Sin rotación es la identidad (la escala hace
/// el resto). `None` si el plano queda de canto (sin área visible).
fn inversa_local(t: &Transformacion) -> Option<(i64, i64, i64, i64)> {
    let (i00, i01, i10, i11) = if t.rota() {
        let [aq, bq, cq, dq] = t.rotacion_q16();
        // Determinante (producto de dos Q16.16: Q32.32); casi cero = plano de canto.
        let det = aq * dq - bq * cq;
        if det.abs() < (ONE as i64 * ONE as i64) / 16 {
            return None;
        }
        // A⁻¹ = cofactores / det (Q16.16).
        ((dq << 32) / det, (-(bq << 32)) / det, (-(cq << 32)) / det, (aq << 32) / det)
    } else {
        (ONE as i64, 0, 0, ONE as i64)
    };
    // 1/escala en Q16.16 (la escala vive acotada en [1/8, 8]).
    let ie = (ONE as i64 * ONE as i64) / t.escala_q16().max(1);
    Some((((i00 * ie) >> 16), ((i01 * ie) >> 16), ((i10 * ie) >> 16), ((i11 * ie) >> 16)))
}

/// Un objeto con la reserva de su contenido: lo que necesita quien lo dibuja por capas (el
/// compositor). Se arma al componer: `ConContenido { objeto, contenido: &escritorio.contenido }`.
#[derive(Copy, Clone)]
pub struct ConContenido<'o, 'c> {
    pub objeto: &'o ObjetoUniversal,
    pub contenido: &'o Contenido<'c>,
}

/// Índice de una capa de contenido (1..=CAPAS_CONTENIDO → 0..).
const fn indice_capa(capa: u8) -> Option<usize> {
    if capa >= 1 && capa as usize <= CAPAS_CONTENIDO { Some(capa as usize - 1) } else { None }
}

/// Una medida del marco (píxeles a tamaño base) dibujada a `marco` veces (Q16.16), redondeada.
/// Con `marco` = 1 da la misma medida.
const fn px_marco(v: u32, marco: i64) -> u32 {
    ((v as i64 * marco + 0x8000) >> 16) as u32
}

/// Q16.16 → entero, redondeando al más cercano.
const fn redondear_q(v: i64) -> i64 {
    (v + 0x8000) >> 16
}

/// SDF de un rect redondeado en coordenadas LOCALES (píxeles base Q16.16, con
/// el origen del rect en (x0, y0)·2^16 y tamaño w×h), devuelto en 1/16 de
/// píxel de PANTALLA: la distancia local se multiplica por la escala (en
/// giros de eje Z es exacta; en caballetes, una aproximación aceptable).
/// Espeja `sdf16_round_rect` de render: radio acotado por el tamaño, distancia
/// euclidiana en las esquinas, medición desde el centro del píxel.
#[inline]
fn sdf16_local(uq: i64, vq: i64, x0: i64, y0: i64, w: i64, h: i64, r: i64, escala: i64) -> i32 {
    let rad = r.min(w / 2).min(h / 2).max(0) << 16;
    let dx = (uq - ((x0 + w / 2) << 16)).abs() - ((w << 15) - rad);
    let dy = (vq - ((y0 + h / 2) << 16)).abs() - ((h << 15) - rad);
    // Acotado para el isqrt: los puntos lejísimos no aportan cobertura.
    let dx = dx.clamp(-(1 << 24), 1 << 24);
    let dy = dy.clamp(-(1 << 24), 1 << 24);
    let d = if dx > 0 && dy > 0 {
        isqrt64((dx * dx + dy * dy) as u64) as i64
    } else {
        dx.max(dy)
    } - rad;
    // Q16.16 de píxel base → 1/16 de píxel de pantalla: (d·escala) está en
    // Q32.32 de píxel de pantalla (producto de dos Q16.16); pasar a 1/16 px es >>32 ·16 = >>28.
    (((d * escala) >> 28) as i64).clamp(-(1 << 20), 1 << 20) as i32
}

/// Partes del dibujo de una ventana (una por matriz que se ve).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct Partes(u8);

impl Partes {
    const SOMBRA: Self = Self(1);
    const CONTENIDO: Self = Self(2);
    const BORDE: Self = Self(4);
    const RESALTADO: Self = Self(8);
    const BRILLO: Self = Self(16);
    /// El camino de siempre: sombra, forma, borde y contenido en un pase.
    const TODAS: Self = Self(1 | 2 | 4);

    const fn tiene(self, o: Self) -> bool {
        self.0 & o.0 != 0
    }
}

// ── Registro de objetos (array fijo, sin alloc) ──────────────────────

pub const MAX_OBJETOS: usize = 16;

/// Registro fijo. El orden de dibujo es la z de escena de cada objeto
/// (`Transformacion::z`); a igual z, primero los inactivos y el activo encima, y
/// entre ellos el orden en que se agregaron.
pub struct RegistroObjetos {
    objetos: [Option<ObjetoUniversal>; MAX_OBJETOS],
    n: usize,
}

impl RegistroObjetos {
    pub fn nuevo() -> Self {
        Self { objetos: core::array::from_fn(|_| None), n: 0 }
    }

    /// Agrega un objeto. `false` si está lleno o el id ya existe.
    pub fn agregar(&mut self, o: ObjetoUniversal) -> bool {
        if self.n >= MAX_OBJETOS || self.buscar(o.id).is_some() {
            return false;
        }
        self.objetos[self.n] = Some(o);
        self.n += 1;
        true
    }

    pub fn buscar(&self, id: u8) -> Option<&ObjetoUniversal> {
        self.objetos[..self.n].iter().flatten().find(|o| o.id == id)
    }

    pub fn buscar_mut(&mut self, id: u8) -> Option<&mut ObjetoUniversal> {
        self.objetos[..self.n].iter_mut().flatten().find(|o| o.id == id)
    }

    pub const fn len(&self) -> usize {
        self.n
    }

    pub const fn esta_vacio(&self) -> bool {
        self.n == 0
    }

    /// Los objetos en orden de dibujo: de z más baja a más alta; a igual z, los
    /// inactivos antes que el activo, y entre ellos el orden del registro.
    pub fn iter(&self) -> impl Iterator<Item = &ObjetoUniversal> {
        let (orden, n) = self.orden();
        orden.into_iter().take(n).filter_map(move |i| self.objetos[i as usize].as_ref())
    }

    /// Los índices del registro en orden de dibujo (ver [`Self::iter`]).
    fn orden(&self) -> ([u8; MAX_OBJETOS], usize) {
        let clave = |i: u8| self.objetos[i as usize].as_ref().map(|o| (o.transformacion.z, o.tiene(ACTIVO)));
        let mut orden = [0u8; MAX_OBJETOS];
        let mut n = 0;
        for i in 0..self.n as u8 {
            if clave(i).is_none() {
                continue;
            }
            // Inserción estable: un objeto pasa a los que tienen clave mayor que la suya.
            let mut j = n;
            while j > 0 && clave(orden[j - 1]) > clave(i) {
                orden[j] = orden[j - 1];
                j -= 1;
            }
            orden[j] = i;
            n += 1;
        }
        (orden, n)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut ObjetoUniversal> {
        self.objetos[..self.n].iter_mut().flatten()
    }

    /// Objeto bajo el punto, respetando el orden de dibujo (el de arriba gana).
    pub fn en_punto(&self, x: i32, y: i32) -> Option<u8> {
        let (orden, n) = self.orden();
        orden[..n].iter().rev().filter_map(|&i| self.objetos[i as usize].as_ref()).find(|o| o.contiene(x, y)).map(|o| o.id)
    }

    /// Dibuja todos en orden de dibujo (ver [`Self::iter`]).
    pub fn dibujar(&self, s: &Surface, p: &Paleta, c: &Contenido) {
        for o in self.iter() {
            o.dibujar(s, p, c);
        }
    }
}

impl Default for RegistroObjetos {
    fn default() -> Self {
        Self::nuevo()
    }
}

// ── Tests ───────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::contenido::CELDAS_BLOQUE;

    /// Lado de las capas de las pruebas (el de antes, fijo).
    const CAPA_LADO: u32 = 16;

    /// Una reserva de prueba (8 bloques).
    fn reserva() -> Contenido<'static> {
        Contenido::nuevo(std::vec::Vec::leak(std::vec![0u32; CELDAS_BLOQUE * 8]))
    }

    /// Las tres capas de contenido de 16 × 16, como eran antes (sin contar como cambio).
    fn con_capas(o: &mut ObjetoUniversal, c: &mut Contenido) {
        for k in 1..=CAPAS_CONTENIDO as u8 {
            o.crear_capa(c, k, CAPA_LADO, CAPA_LADO).unwrap();
        }
        o.tomar_cambios();
    }

    /// π/2 dividido `n` (ángulos de las pruebas, en Q64).
    fn cuarto(n: i64) -> Q64 {
        Q64(Q64::PI_2.0 / n as i128)
    }

    /// Punto local (píxeles, relativo al centro) girado por `q`, en Q16.16
    /// (para comparar con lo que pinta el bucle por píxel).
    struct P16 {
        x: i64,
        y: i64,
    }
    fn rotar_px(q: Cuaternion, lx: i64, ly: i64) -> P16 {
        let v = q.rotar(Vector3::new(Q64::de_entero(lx), Q64::de_entero(ly), Q64::CERO));
        P16 { x: (v.x.0 >> 48) as i64, y: (v.y.0 >> 48) as i64 }
    }

    #[test]
    fn ventana_ocupa_su_rect_exacto() {
        for r in [Rect::new(10, 20, 200, 120), Rect::new(-5, 7, 201, 99), Rect::new(0, 0, 1, 1)] {
            let o = ObjetoUniversal::ventana(1, r, "t");
            assert_eq!(o.rect_pantalla(), r);
            assert_eq!(o.area(), r.outset(ObjetoUniversal::MARGEN_SOMBRA));
            assert_eq!(o.cambios(), 0);
        }
    }

    /// La unión cuerpo/cabecera debe ser RECTA: junto al borde superior del
    /// cuerpo no hay color de cabecera (el pinch de las curvas se tapa).
    #[test]
    fn la_union_cabecera_cuerpo_es_recta() {
        extern crate std;
        use std::vec;

        const W: u32 = 400;
        const H: u32 = 300;
        let mut buf = vec![0u32; (W * H) as usize];
        let s = unsafe { Surface::new(buf.as_mut_ptr(), W, H, W, 16, 8, 0) };
        let paleta = Paleta::oscura();
        let o = ObjetoUniversal::ventana(1, Rect::new(100, 60, 200, 140), "t");
        o.dibujar(&s, &paleta, &Contenido::vacio());

        let r = o.rect_pantalla();
        let hc = ObjetoUniversal::ALTO_CABECERA as i32;
        // Un píxel dentro de la esquina superior izquierda del cuerpo: con
        // el cuerpo redondeado en 4 esquinas quedaba color de cabecera.
        let (xj, yj) = (r.x + 2, r.y + hc + 1);
        assert_eq!(buf[yj as usize * W as usize + xj as usize], s.pack(paleta.vista),
            "la esquina sup-izq del cuerpo es recta (color del cuerpo)");
        let (xd, yd) = (r.x + r.w as i32 - 3, r.y + hc + 1);
        assert_eq!(buf[yd as usize * W as usize + xd as usize], s.pack(paleta.vista),
            "la esquina sup-der del cuerpo es recta (color del cuerpo)");
        // Y la cabecera justo arriba sigue siendo cabecera (ventana inactiva).
        let (xc, yc) = (r.x + 10, r.y + hc - 3);
        assert_eq!(buf[yc as usize * W as usize + xc as usize], s.pack(paleta.cabecera_inactiva),
            "la cabecera sigue arriba de la unión");
    }

    #[test]
    fn objeto_de_calculo_no_se_dibuja() {
        let o = ObjetoUniversal::calculo(3);
        assert!(o.es_visible());
        assert!(o.area().is_empty());
        assert!(!o.contiene(0, 0));
    }

    #[test]
    fn mover_toca_solo_la_capa_0() {
        let mut o = ObjetoUniversal::ventana(1, Rect::new(0, 0, 100, 50), "t");
        let mut ct = reserva();
        con_capas(&mut o, &mut ct);
        o.llenar_capa(&mut ct, 1, 0x112233);
        o.tomar_cambios();
        let antes = o.capa(&ct, 1).unwrap().to_vec();
        o.mover(30, -10);
        assert_eq!(o.cambios(), 1 << CAPA_TRANSFORMACION);
        assert_eq!(o.rect_pantalla(), Rect::new(30, -10, 100, 50));
        assert_eq!(o.capa(&ct, 1).unwrap().to_vec(), antes);
    }

    #[test]
    fn rotar_con_cuaternion_no_toca_el_contenido() {
        let mut o = ObjetoUniversal::ventana(1, Rect::new(0, 0, 200, 100), "t");
        let mut ct = reserva();
        con_capas(&mut o, &mut ct);
        o.poner_celda(&mut ct, 2, 3, 4, 0xABCDEF);
        o.tomar_cambios();
        let c1 = o.capa(&ct, 1).unwrap().to_vec();
        let c2 = o.capa(&ct, 2).unwrap().to_vec();
        o.rotar(cuarto(1)); // 90°
        assert_eq!(o.cambios(), 1 << CAPA_TRANSFORMACION);
        assert_eq!(o.capa(&ct, 1).unwrap().to_vec(), c1);
        assert_eq!(o.capa(&ct, 2).unwrap().to_vec(), c2);
        // 200×100 girado 90° alrededor del centro (100, 50) → caja ~100×200.
        let r = o.rect_pantalla();
        assert!((r.w as i32 - 100).abs() <= 2 && (r.h as i32 - 200).abs() <= 2, "{r:?}");
        assert!((r.centro().x - 100).abs() <= 1 && (r.centro().y - 50).abs() <= 1, "{r:?}");
    }

    #[test]
    fn escalar_agranda_alrededor_del_centro() {
        let mut o = ObjetoUniversal::ventana(1, Rect::new(100, 100, 100, 60), "t");
        o.escalar(Q64::de_entero(2));
        assert_eq!(o.rect_pantalla(), Rect::new(50, 70, 200, 120));
        o.escalar(Q64::UNO); // sin cambio real: no marca nada nuevo
        o.tomar_cambios();
        o.escalar(Q64::UNO);
        assert_eq!(o.cambios(), 0);
        // El tope se dice: de 2 a 16 no se puede (queda en 8).
        assert!(!o.escalar(Q64::de_entero(8)));
        assert!(o.escalar(Q64::de_fraccion(1, 2)), "de 8 a 4 sí");
    }

    #[test]
    fn contenido_sin_rotar_cubre_el_bloque_entero() {
        extern crate std;
        use std::vec;

        const W: u32 = 520;
        const H: u32 = 380;
        let mut buf = vec![0u32; (W * H) as usize];
        let s = unsafe { Surface::new(buf.as_mut_ptr(), W, H, W, 16, 8, 0) };
        let mut o = ObjetoUniversal::ventana(1, Rect::new(100, 100, 240, 160), "t");
        let mut ct = reserva();
        con_capas(&mut o, &mut ct);
        o.escalar(Q64::de_entero(2));
        o.llenar_capa(&mut ct, 1, 0xFF00FF);
        o.dibujar(&s, &Paleta::oscura(), &ct);

        // celda = min(ancho·2 − 2, alto·2 − cabecera − radio/2) / 16
        //       = min(478, 269) / 16 = 16 → bloque de 256×256 px.
        let lado = 16 * ((2 * 160 - ObjetoUniversal::ALTO_CABECERA as i32
            - (ObjetoUniversal::RADIO / 2) as i32) / 16);
        let cuenta = buf.iter().filter(|&&px| px == 0x00FF00FF).count();
        assert_eq!(cuenta, (lado * lado) as usize, "el bloque sin rotar es sólido");
    }

    #[test]
    fn rotado_y_ampliado_sin_agujeros() {
        extern crate std;
        use std::vec;

        const W: u32 = 640;
        const H: u32 = 520;
        let mut buf = vec![0u32; (W * H) as usize];
        let s = unsafe { Surface::new(buf.as_mut_ptr(), W, H, W, 16, 8, 0) };

        // Ventana 240×160 ampliada 2×: celdas de 16 px. A 45° los centros de
        // celdas vecinas se separan ~22.6 px; estampar cuadrados de celda+1
        // dejaba rendijas visibles. La fila de un bloque sólido convexo debe
        // ser un tramo contiguo: si hay agujeros, este test los ve.
        let mut o = ObjetoUniversal::ventana(1, Rect::new(150, 120, 240, 160), "t");
        let mut ct = reserva();
        con_capas(&mut o, &mut ct);
        o.escalar(Q64::de_entero(2));
        o.llenar_capa(&mut ct, 1, 0xFF00FF);
        o.rotar(cuarto(2)); // 45°
        o.dibujar(&s, &Paleta::oscura(), &ct);

        let magenta = 0x00FF00FFu32; // 0xFF00FF con r<<16 | b
        let r = o.rect_pantalla();
        let hc = ObjetoUniversal::ALTO_CABECERA;
        let cli = Rect::new(
            r.x + 1,
            r.y + hc as i32,
            r.w.saturating_sub(2),
            r.h.saturating_sub(hc + ObjetoUniversal::RADIO / 2),
        );
        // El cliente puede salirse de la superficie (ventana girada); el
        // barrido queda dentro de ella (afuera no hay nada pintado).
        let (xlo, xhi) = (cli.x.max(0), (cli.x + cli.w as i32).min(W as i32));
        let (ylo, yhi) = (cli.y.max(0), (cli.y + cli.h as i32).min(H as i32));
        let mut filas_con_bloque = 0;
        for y in ylo..yhi {
            let fila = y as usize * W as usize;
            let mut primera = None;
            let mut ultima = None;
            for x in xlo..xhi {
                if buf[fila + x as usize] == magenta {
                    if primera.is_none() {
                        primera = Some(x);
                    }
                    ultima = Some(x);
                }
            }
            if let (Some(a), Some(bx)) = (primera, ultima) {
                filas_con_bloque += 1;
                for x in a..=bx {
                    assert_eq!(
                        buf[fila + x as usize],
                        magenta,
                        "agujero en ({x}, {y}): la fila del bloque rotado debe ser contigua",
                    );
                }
            }
        }
        assert!(filas_con_bloque > 50, "el bloque rotado debe cubrir muchas filas");
    }

    #[test]
    fn rotado_celda_pequena_sin_agujeros() {
        extern crate std;
        use std::vec;

        // Ventana 240×160 a 1.5×: celdas base de 6 px (9 px en pantalla, menos
        // de 16). Con la división de índice equivocada (÷16 en vez de ÷celda)
        // el muestreo leía la esquina de la matriz; la contigüidad con relleno
        // sólido sigue igual.
        const W: u32 = 560;
        const H: u32 = 460;
        let mut buf = vec![0u32; (W * H) as usize];
        let s = unsafe { Surface::new(buf.as_mut_ptr(), W, H, W, 16, 8, 0) };
        let mut o = ObjetoUniversal::ventana(1, Rect::new(250, 150, 240, 160), "t");
        let mut ct = reserva();
        con_capas(&mut o, &mut ct);
        o.escalar(Q64::de_fraccion(3, 2));
        o.llenar_capa(&mut ct, 1, 0xFF00FF);
        o.rotar(cuarto(2)); // 45°
        o.dibujar(&s, &Paleta::oscura(), &ct);

        let magenta = 0x00FF00FFu32;
        let r = o.rect_pantalla();
        let hc = ObjetoUniversal::ALTO_CABECERA;
        let cli = Rect::new(
            r.x + 1,
            r.y + hc as i32,
            r.w.saturating_sub(2),
            r.h.saturating_sub(hc + ObjetoUniversal::RADIO / 2),
        );
        let (xlo, xhi) = (cli.x.max(0), (cli.x + cli.w as i32).min(W as i32));
        let (ylo, yhi) = (cli.y.max(0), (cli.y + cli.h as i32).min(H as i32));
        let mut filas = 0;
        for y in ylo..yhi {
            let fila = y as usize * W as usize;
            let (mut primera, mut ultima) = (None, None);
            for x in xlo..xhi {
                if buf[fila + x as usize] == magenta {
                    if primera.is_none() {
                        primera = Some(x);
                    }
                    ultima = Some(x);
                }
            }
            if let (Some(a), Some(bx)) = (primera, ultima) {
                filas += 1;
                for x in a..=bx {
                    assert_eq!(buf[fila + x as usize], magenta, "agujero en ({x}, {y})");
                }
            }
        }
        assert!(filas > 50, "el bloque rotado debe cubrir muchas filas");
    }

    #[test]
    fn rotado_muestrea_la_celda_correcta_con_celda_de_26_px() {
        extern crate std;
        use std::vec;

        // Ventana 420×470 → celdas base de 26 px (> 16): con el índice dividido
        // por CAPA_LADO en vez de por la celda, el índice se iba de rango y el
        // proceso moría al pulsar R en una ventana ampliada; con la geometría
        // rígida el índice siempre cabe, pero las celdas se leerían cruzadas:
        // el color exacto de cada celda lo ve igual.
        const W: u32 = 640;
        const H: u32 = 560;
        let mut buf = vec![0u32; (W * H) as usize];
        let s = unsafe { Surface::new(buf.as_mut_ptr(), W, H, W, 16, 8, 0) };
        let (wx, wy) = (90i32, 20i32);
        let mut o = ObjetoUniversal::ventana(1, Rect::new(wx, wy, 420, 470), "t");
        let mut ct = reserva();
        con_capas(&mut o, &mut ct);
        // Color único por celda: rojo codifica la columna, verde la fila.
        for fy in 0..CAPA_LADO as u32 {
            for fx in 0..CAPA_LADO as u32 {
                let c = ((16 + fx * 15) << 16) | ((16 + fy * 15) << 8) | 244;
                o.poner_celda(&mut ct, 1, fx, fy, c);
            }
        }
        o.rotar(cuarto(1)); // 90°
        o.dibujar(&s, &Paleta::oscura(), &ct);

        // Geometría local (la misma cuenta que GeomLocal, escrita aparte a
        // propósito para no probar el código consigo mismo).
        let (w, h) = (420i64, 470i64);
        let hc = ObjetoUniversal::ALTO_CABECERA as i64;
        let cw = w - 2;
        let ch = h - hc - (ObjetoUniversal::RADIO / 2) as i64;
        let celda = cw.min(ch) / 16;
        assert_eq!(celda, 26, "420×470 → celda base 26");
        let lado = celda * 16;
        let bu0 = 1 + (cw - lado) / 2;
        let bv0 = hc + (ch - lado) / 2;
        let (cx, cy) = (wx as i64 + w / 2, wy as i64 + h / 2);
        let q = o.rotacion();

        // Cada centro de celda, proyectado hacia adelante con el cuaternión
        // (misma matemática que el dibujo, escrita aparte), debe caer sobre un
        // píxel del color EXACTO de esa celda.
        for fy in 0..CAPA_LADO as u32 {
            for fx in 0..CAPA_LADO as u32 {
                let lx = bu0 + fx as i64 * celda + celda / 2 - w / 2;
                let ly = bv0 + fy as i64 * celda + celda / 2 - h / 2;
                let v = rotar_px(q, lx, ly);
                let sx = (cx + (((v.x + 0x8000) >> 16) as i64)) as u32;
                let sy = (cy + (((v.y + 0x8000) >> 16) as i64)) as u32;
                let esperado = ((16 + fx * 15) << 16) | ((16 + fy * 15) << 8) | 244;
                assert_eq!(
                    buf[(sy * W + sx) as usize],
                    esperado,
                    "celda ({fx},{fy}) proyecta en ({sx},{sy}) con otro color",
                );
            }
        }
    }

    #[test]
    fn rotado_muestrea_la_celda_correcta_con_celda_de_6_px() {
        extern crate std;
        use std::vec;

        // 240×160 sin escalar → celdas base de 6 px (≠ 16): la regresión del
        // índice dividido por CAPA_LADO se ve con color exacto por celda.
        const W: u32 = 560;
        const H: u32 = 480;
        let mut buf = vec![0u32; (W * H) as usize];
        let s = unsafe { Surface::new(buf.as_mut_ptr(), W, H, W, 16, 8, 0) };
        let (wx, wy) = (160i32, 160i32);
        let mut o = ObjetoUniversal::ventana(1, Rect::new(wx, wy, 240, 160), "t");
        let mut ct = reserva();
        con_capas(&mut o, &mut ct);
        for fy in 0..CAPA_LADO as u32 {
            for fx in 0..CAPA_LADO as u32 {
                let c = ((16 + fx * 15) << 16) | ((16 + fy * 15) << 8) | 244;
                o.poner_celda(&mut ct, 1, fx, fy, c);
            }
        }
        o.rotar(cuarto(1)); // 90°
        o.dibujar(&s, &Paleta::oscura(), &ct);

        let (w, h) = (240i64, 160i64);
        let hc = ObjetoUniversal::ALTO_CABECERA as i64;
        let cw = w - 2;
        let ch = h - hc - (ObjetoUniversal::RADIO / 2) as i64;
        let celda = cw.min(ch) / 16;
        assert_eq!(celda, 6, "240×160 → celda base 6");
        let lado = celda * 16;
        let bu0 = 1 + (cw - lado) / 2;
        let bv0 = hc + (ch - lado) / 2;
        let (cx, cy) = (wx as i64 + w / 2, wy as i64 + h / 2);
        let q = o.rotacion();
        for fy in 0..CAPA_LADO as u32 {
            for fx in 0..CAPA_LADO as u32 {
                let lx = bu0 + fx as i64 * celda + celda / 2 - w / 2;
                let ly = bv0 + fy as i64 * celda + celda / 2 - h / 2;
                let v = rotar_px(q, lx, ly);
                let sx = (cx + (((v.x + 0x8000) >> 16) as i64)) as u32;
                let sy = (cy + (((v.y + 0x8000) >> 16) as i64)) as u32;
                let esperado = ((16 + fx * 15) << 16) | ((16 + fy * 15) << 8) | 244;
                assert_eq!(
                    buf[(sy * W + sx) as usize],
                    esperado,
                    "celda ({fx},{fy}) proyecta en ({sx},{sy}) con otro color",
                );
            }
        }
    }

    #[test]
    fn rotar_no_cambia_el_tamano_pintado() {
        extern crate std;
        use std::vec;

        // El marco es un cuerpo rígido: la cantidad de píxeles pintados
        // (ventana + sombra, contra un fondo exclusivo) debe quedar constante
        // al rotar. El dibujo viejo estampaba la CAJA de la ventana girada:
        // a 45° pintaba ~2× más píxeles que a 0°. La tolerancia cubre la
        // rasterización (±perímetro); el bug viejo daba ~+90%.
        const W: u32 = 640;
        const H: u32 = 520;
        let fondo = 0x0011AA22u32; // nadie del tema pinta este verde
        let cuenta = |angulo: Q64| {
            let mut buf = vec![fondo; (W * H) as usize];
            let s = unsafe { Surface::new(buf.as_mut_ptr(), W, H, W, 16, 8, 0) };
            let mut o = ObjetoUniversal::ventana(1, Rect::new(200, 180, 240, 160), "t");
            o.rotar(angulo);
            o.dibujar(&s, &Paleta::oscura(), &Contenido::vacio());
            buf.iter().filter(|&&px| px != fondo).count()
        };
        let base = cuenta(Q64::CERO);
        assert!(base > 30_000, "la ventana debe pintar de veras: {base}");
        for ang in [cuarto(12), cuarto(8), cuarto(6), cuarto(4)] {
            let c = cuenta(ang);
            let dif = c.abs_diff(base);
            assert!(
                dif * 100 <= base * 5,
                "rotar {} cambió el tamaño pintado: {c} vs {base} a 0°",
                (ang.0 as i128 * 90 / Q64::PI_2.0 as i128) as i64,
            );
        }
    }

    #[test]
    fn ventana_rotada_se_clickea_por_su_forma() {

        // 200×120 a 45°: un punto junto a la esquina girada responde; la
        // esquina muerta de la caja envolvente (la "forma" del dibujo viejo)
        // no. A 90° la ventana llena su caja exacta, así que ahí no hay
        // esquinas muertas que probar.
        let mut o = ObjetoUniversal::ventana(1, Rect::new(0, 0, 200, 120), "t");
        o.rotar(cuarto(8)); // 45°
        let q = o.rotacion();
        // Local (196, 4) → relativo al centro (96, −56) → proyección.
        let v = rotar_px(q, 96, -56);
        let px = 100 + ((v.x + 0x8000) >> 16) as i32;
        let py = 60 + ((v.y + 0x8000) >> 16) as i32;
        assert!(o.contiene(px, py), "la esquina girada ({px},{py}) debe caer dentro");
        let r = o.rect_pantalla();
        assert!(
            !o.contiene(r.x, r.y),
            "la esquina de la caja ({},{}) no es de la ventana",
            r.x,
            r.y,
        );
        // Sin rotar: el rect de la ventana responde; afuera, no.
        let o2 = ObjetoUniversal::ventana(2, Rect::new(0, 0, 200, 120), "t");
        assert!(o2.contiene(150, 60) && o2.contiene(199, 100));
        assert!(!o2.contiene(200, 100) && !o2.contiene(150, 120) && !o2.contiene(199, 119));
    }

    #[test]
    fn boton_en_en_ventana_rotada_90() {

        // 200×120 girada 90°: el botón cerrar (arriba a la derecha de la
        // ventana) queda abajo a la derecha; los botones de la CAJA no existen.
        let mut o = ObjetoUniversal::ventana(1, Rect::new(0, 0, 200, 120), "t");
        o.rotar(cuarto(1));
        let q = o.rotacion();
        // Centros locales: cerrar (177, 23), minimizar (145, 23); centro (100, 60).
        let proyecta = |lx: i32, ly: i32| {
            let v = rotar_px(q, lx as i64, ly as i64);
            (100 + ((v.x + 0x8000) >> 16) as i32, 60 + ((v.y + 0x8000) >> 16) as i32)
        };
        let (cx, cy) = proyecta(77, -37); // cerrar, relativo al centro
        assert_eq!(o.boton_en(cx, cy), Some(BotonCabecera::Cerrar), "cerrar en ({cx},{cy})");
        let (mx, my) = proyecta(45, -37); // minimizar, relativo al centro
        assert_eq!(o.boton_en(mx, my), Some(BotonCabecera::Minimizar), "minimizar en ({mx},{my})");
        // Un clic en el cuerpo no es ningún botón.
        let (bx, by) = proyecta(0, 30);
        assert_eq!(o.boton_en(bx, by), None);
        // A 45° la esquina muerta de la caja envolvente no es ningún botón.
        let mut o45 = ObjetoUniversal::ventana(2, Rect::new(0, 0, 200, 120), "t");
        o45.rotar(cuarto(8));
        let r45 = o45.rect_pantalla();
        assert_eq!(o45.boton_en(r45.x + r45.w as i32 - 12, r45.y + 12), None);
    }

    #[test]
    fn sobre_cabecera_rotada() {

        // A 90° la cabecera gira con el cuerpo: el centro de la cabecera
        // (100, 23 → rel (0, −37)) cae a la derecha del centro; el cuerpo no.
        let mut o = ObjetoUniversal::ventana(1, Rect::new(0, 0, 200, 120), "t");
        o.rotar(cuarto(1));
        let q = o.rotacion();
        let proyecta = |lx: i32, ly: i32| {
            let v = rotar_px(q, lx as i64, ly as i64);
            (100 + ((v.x + 0x8000) >> 16) as i32, 60 + ((v.y + 0x8000) >> 16) as i32)
        };
        let (cx, cy) = proyecta(0, -37);
        assert!(o.sobre_cabecera(cx, cy), "({cx},{cy}) es cabecera");
        let (bx, by) = proyecta(0, 30);
        assert!(!o.sobre_cabecera(bx, by), "({bx},{by}) es cuerpo");
        // A 45° la caja tiene esquinas muertas: arriba a la derecha no hay
        // cabecera.
        let mut o45 = ObjetoUniversal::ventana(2, Rect::new(0, 0, 200, 120), "t");
        o45.rotar(cuarto(8));
        let r45 = o45.rect_pantalla();
        assert!(!o45.sobre_cabecera(r45.x + r45.w as i32 - 12, r45.y + 12));
    }

    #[test]
    fn encender_y_activar_avisan_las_matrices_que_cambian() {
        let mut o = ObjetoUniversal::ventana(1, Rect::new(0, 0, 80, 60), "t");
        assert_eq!(o.activas(), tabla_ids::ACTIVAS_DISENO, "una ventana nace con las de diseño y el control");
        o.encender(matriz::BRILLO, false);
        assert_eq!(o.tomar_cambios(), 1 << matriz::BRILLO);
        o.encender(matriz::BRILLO, false);
        assert_eq!(o.cambios(), 0, "sin cambio, sin aviso");
        o.poner_estado(ACTIVO, true);
        let esperado = (1 << matriz::TRANSFORMACION) | (1 << matriz::SOMBRA) | (1 << matriz::CONTENIDO) | (1 << matriz::RESALTADO);
        assert_eq!(o.tomar_cambios(), esperado);
        o.minimizar();
        assert_eq!(o.tomar_cambios(), 1 | (tabla_ids::ACTIVAS_DISENO & SENALES & !(1 << matriz::BRILLO)), "el brillo está apagado");
        o.cerrar();
        assert_eq!(o.activas() & CONTROL, 0, "cerrado no se compone");
        assert_eq!(ObjetoUniversal::calculo(2).activas(), 0, "el de cómputo no dibuja nada");
    }

    #[test]
    fn contenido_solo_marca_si_cambia() {
        let mut o = ObjetoUniversal::ventana(1, Rect::new(0, 0, 50, 50), "t");
        let mut ct = reserva();
        con_capas(&mut o, &mut ct);
        o.llenar_capa(&mut ct, 1, 0);
        assert_eq!(o.cambios(), 0);
        o.llenar_capa(&mut ct, 3, 0xFF);
        // Las celdas son de la matriz CONTENIDO de la tabla de ids.
        assert_eq!(o.cambios(), 1 << matriz::CONTENIDO);
        o.poner_celda(&mut ct, 9, 0, 0, 1); // capa inexistente: ignorada
        o.poner_celda(&mut ct, 1, 99, 0, 1); // fuera de la matriz: ignorada
        assert_eq!(o.cambios(), 1 << matriz::CONTENIDO);
    }

    #[test]
    fn danio_da_zona_vieja_y_nueva() {
        let mut o = ObjetoUniversal::ventana(1, Rect::new(0, 0, 40, 40), "t");
        let m = ObjetoUniversal::MARGEN_SOMBRA;
        o.mover(100, 0);
        let (antes, ahora) = o.tomar_danio();
        assert_eq!(antes, Rect::new(0, 0, 40, 40).outset(m));
        assert_eq!(ahora, Rect::new(100, 0, 40, 40).outset(m));
        // Segunda vez sin cambios: vieja = nueva.
        let (a2, b2) = o.tomar_danio();
        assert_eq!(a2, b2);
        o.cerrar();
        let (_, cerrada) = o.tomar_danio();
        assert!(cerrada.is_empty());
    }

    #[test]
    fn registro_respeta_orden_de_dibujo_en_clics() {
        let mut reg = RegistroObjetos::nuevo();
        assert!(reg.agregar(ObjetoUniversal::ventana(1, Rect::new(0, 0, 100, 100), "a")));
        assert!(reg.agregar(ObjetoUniversal::ventana(2, Rect::new(50, 50, 100, 100), "b")));
        assert!(!reg.agregar(ObjetoUniversal::calculo(2)), "id repetido");
        // Zona común: gana la última (dibujada encima).
        assert_eq!(reg.en_punto(75, 75), Some(2));
        // Si la 1 está activa, va encima.
        reg.buscar_mut(1).unwrap().poner_estado(ACTIVO, true);
        assert_eq!(reg.en_punto(75, 75), Some(1));
        let ids = |r: &RegistroObjetos| r.iter().map(|o| o.id).collect::<std::vec::Vec<_>>();
        assert_eq!(ids(&reg), [2, 1], "el activo se dibuja al final");
        // La z de escena manda sobre el activo: la 2 más alta queda encima.
        reg.buscar_mut(2).unwrap().poner_z(Q64::UNO);
        assert_eq!(reg.en_punto(75, 75), Some(2));
        assert_eq!(ids(&reg), [1, 2]);
        reg.buscar_mut(2).unwrap().poner_z(Q64::CERO);
        assert_eq!(reg.en_punto(75, 75), Some(1));
        reg.buscar_mut(1).unwrap().cerrar();
        assert_eq!(reg.en_punto(10, 10), None);
    }

    #[test]
    fn registro_lleno() {
        let mut reg = RegistroObjetos::nuevo();
        for i in 0..MAX_OBJETOS as u8 {
            assert!(reg.agregar(ObjetoUniversal::calculo(i)));
        }
        assert!(!reg.agregar(ObjetoUniversal::calculo(200)));
        assert_eq!(reg.len(), MAX_OBJETOS);
    }
}
