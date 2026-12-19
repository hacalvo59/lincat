#![no_std]

use motor::q64::Q64;
use motor::Point2D;
use ring::Ring;

// ──────────────────────────────────────────────────────────────────────────────
// Eventos
// ──────────────────────────────────────────────────────────────────────────────

/// Evento que circula por el bus.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Evento {
    Nulo,
    /// El ratón se movió a la posición `p` (pantalla).
    MouseMove(Point2D),
    /// Se hizo clic en la posición `p`.
    MouseClick(Point2D),
    /// Se soltó el botón del ratón en la posición `p`.
    MouseSuelto(Point2D),
    /// Click con el botón derecho: no arrastra ni acciona widgets.
    MouseAuxClick(Point2D),
    /// Se apretó el botón del medio (rueda) en `p`: rotar o desplazar la vista.
    MouseMedio(Point2D),
    /// Se soltó el botón del medio en `p`.
    MouseMedioSuelto(Point2D),
    /// La ruleta del mouse se movió: `+1` arriba (zoom in), `-1` abajo (zoom out).
    Rueda(i32),
    /// Se presionó la tecla con código `k`.
    TeclaPresionada(u32),
    /// Se liberó la tecla con código `k`.
    TeclaLiberada(u32),
    /// El usuario pidió salir de la aplicación.
    Salir,

    /// Registro fijo: cabecera de 32 bits + byte de control + dato de 128 (ver
    /// `evento_registro`). Los campos van directo en la variante (no en un struct
    /// aparte) para que el evento entero mida 32 bytes: un Q64 en un paquete y un ciclo.
    Registro { cab: u32, control: u8, dato: u128 },
}

// Todas las casillas del anillo miden lo mismo: un registro con un Q64 entero cabe en 32 bytes.
const _: () = assert!(core::mem::size_of::<Evento>() == 32);

impl From<evento_registro::Evento> for Evento {
    fn from(r: evento_registro::Evento) -> Self {
        Evento::Registro { cab: r.cab, control: r.control, dato: r.dato }
    }
}

impl Evento {
    /// El registro, si el evento es uno.
    pub const fn registro(&self) -> Option<evento_registro::Evento> {
        match *self {
            Evento::Registro { cab, control, dato } => Some(evento_registro::Evento { cab, control, dato }),
            _ => None,
        }
    }
}

// ──────────────────────────────────────────────────────────────────────────────
// Bus
// ──────────────────────────────────────────────────────────────────────────────

/// Bus SPSC (un productor, un consumidor) de eventos.
/// Capacidad fija de 64 eventos.
pub struct Bus {
    anillo: Ring<Evento, 64>,
}

impl Bus {
    pub const fn nuevo() -> Self {
        Self {
            anillo: Ring::new(),
        }
    }

    /// Publica un evento (lado productor). `false` si el bus está lleno: el
    /// evento no entra y quien publica decide qué hacer.
    #[must_use = "devuelve false si el bus está lleno"]
    pub fn publicar(&self, ev: Evento) -> bool {
        self.anillo.push(ev)
    }

    /// Lee un evento pendiente (lado consumidor). `None` si no hay.
    pub fn recibir(&self) -> Option<Evento> {
        self.anillo.pop()
    }

    /// Publica un registro fijo en el bus. `false` si está lleno.
    #[must_use = "devuelve false si el bus está lleno"]
    pub fn publicar_registro(&self, r: evento_registro::Evento) -> bool {
        self.anillo.push(r.into())
    }

    /// Lee un registro pendiente, o `None` si el próximo evento no es un
    /// registro (o no hay ninguno). Un evento de otro tipo NO se consume:
    /// queda para `recibir`.
    pub fn recibir_registro(&self) -> Option<evento_registro::Evento> {
        let r = self.anillo.peek()?.registro()?;
        let _ = self.anillo.pop();
        Some(r)
    }

    /// Publica el aviso "la capa `capa` del objeto `id` cambió". El bus no lleva
    /// la matriz, solo el aviso (como el pulso de sincronismo de un TV).
    /// `false` si el bus está lleno.
    #[must_use = "devuelve false si el bus está lleno"]
    pub fn publicar_cambio_capa(&self, id: u8, capa: u8) -> bool {
        self.publicar_registro(evento_registro::Evento::cambio_capa(id, capa))
    }

    /// Publica un Q64.64 para la matriz `matriz` del objeto `entidad`, entero
    /// en un solo paquete. `false` si el bus está lleno.
    pub fn publicar_q64(&self, entidad: u8, matriz: u8, v: Q64) -> bool {
        self.anillo.push(evento_registro::Evento::q64(entidad, matriz, v).into())
    }

    /// Si lo próximo es un Q64, lo saca: `(entidad, matriz, valor)`. Cualquier
    /// otro evento NO se consume.
    pub fn recibir_q64(&self) -> Option<(u8, u8, Q64)> {
        let r = self.anillo.peek()?.registro()?;
        let v = r.valor_q64()?;
        let _ = self.anillo.pop();
        Some((r.entidad(), r.matriz(), v))
    }

    /// Eventos descartados desde el arranque por bus lleno. Si crece, el
    /// consumidor perdió flags y debe asumir que todo cambió.
    pub fn perdidos(&self) -> u32 {
        self.anillo.perdidos()
    }

    pub fn esta_vacio(&self) -> bool {
        self.anillo.is_empty()
    }
}

impl Default for Bus {
    fn default() -> Self {
        Self::nuevo()
    }
}

// ── Registro fijo (cabecera 32 + control 8 + dato 128), tabla de lógica única, escritorio, entidades y ventanas ─
pub mod evento_registro;
/// Buzones por jerarquía (el planificador del bus, parte 1).
pub mod buzones;
/// El ciclo T: vueltas de período fijo con el reloj invariante (el planificador, parte 3).
pub mod ciclo;
/// El planificador: un trabajador fijo por núcleo (parte 2).
pub mod planificador;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_q64_viaja_entero_en_un_paquete() {
        let bus = Bus::nuevo();
        let valores = [Q64::CERO, Q64::UNO, -Q64::UNO, Q64::de_fraccion(-12_345, 1000), Q64::MAX, Q64::MIN, Q64(0x0000_0001_FFFF_FFFF_FFFF_FFFF)];
        for (k, &v) in valores.iter().enumerate() {
            assert!(bus.publicar_q64(9, k as u8, v));
        }
        assert_eq!(bus.anillo.len(), valores.len(), "un paquete por valor");
        for (k, &v) in valores.iter().enumerate() {
            assert_eq!(bus.recibir_q64(), Some((9, k as u8, v)));
        }
        assert!(bus.esta_vacio());
    }

    #[test]
    fn con_el_bus_lleno_el_q64_no_entra_y_se_cuenta() {
        let bus = Bus::nuevo();
        for _ in 0..64 {
            assert!(bus.publicar(Evento::Rueda(1)));
        }
        assert!(!bus.publicar_q64(1, 2, Q64::UNO));
        assert_eq!(bus.perdidos(), 1);
    }

    #[test]
    fn recibir_q64_no_se_lleva_otros_eventos() {
        let bus = Bus::nuevo();
        assert!(bus.publicar(Evento::Rueda(1)));
        assert!(bus.publicar_cambio_capa(3, 1));
        assert!(bus.publicar_q64(4, 5, Q64::de_entero(7)));
        assert_eq!(bus.recibir_q64(), None, "primero hay una rueda");
        assert_eq!(bus.recibir(), Some(Evento::Rueda(1)));
        assert_eq!(bus.recibir_q64(), None, "después un cambio de capa");
        let cambio = bus.recibir_registro().unwrap();
        assert!(cambio.es_cambio_capa() && !cambio.es_dato());
        assert_eq!(bus.recibir_q64(), Some((4, 5, Q64::de_entero(7))));
    }

    #[test]
    fn recibir_registro_no_pierde_otros_eventos() {
        let bus = Bus::nuevo();
        assert!(bus.publicar(Evento::MouseClick(Point2D::new(3, 4))));
        let r = evento_registro::Evento::request(1, 2, 42);
        assert!(bus.publicar_registro(r));
        // El clic va primero: recibir_registro no lo toca.
        assert_eq!(bus.recibir_registro(), None);
        assert_eq!(bus.recibir(), Some(Evento::MouseClick(Point2D::new(3, 4))));
        assert_eq!(bus.recibir_registro(), Some(r));
        assert!(bus.esta_vacio());
    }

    #[test]
    fn cambio_de_capa_viaja_como_registro() {
        let bus = Bus::nuevo();
        assert!(bus.publicar_cambio_capa(12, 3));
        let ev = bus.recibir_registro().unwrap();
        assert!(ev.es_cambio_capa());
        assert!(!ev.es_request());
        assert_eq!((ev.entidad(), ev.matriz()), (12, 3));
    }

    #[test]
    fn bus_lleno_cuenta_perdidos() {
        let bus = Bus::nuevo();
        for i in 0..70 {
            assert_eq!(bus.publicar(Evento::Nulo), i < 64, "el 65 ya no entra y lo dice");
        }
        assert_eq!(bus.perdidos(), 6);
    }
}
