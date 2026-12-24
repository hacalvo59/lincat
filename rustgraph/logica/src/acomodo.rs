//! El acomodo: cómo se reparte el espacio de un contenedor entre lo que lleva adentro cuando
//! cambia de tamaño. Desde la versión 26.
//!
//! Son dos tablas chicas que viajan en la casilla 31 de la capa 0 de cada tensor
//! ([`crate::tensor::c0::ACOMODO`]): la del widget como hijo ([`Acomodo`]: si se estira, cómo
//! se alinea, su mínimo) y la del contenedor ([`Reparto`]: fila o columna, pareja, separación y
//! margen). El vocabulario es el de acomodo de los escritorios (estirar, alinear, mínimo); el
//! reparto es nuestro. La fila no sabe qué es cada hijo: solo lee su casilla.
//!
//! ```text
//!  casilla 31 de la capa 0 (128 bits)
//!  bit 0       estirar a lo ancho
//!  bit 1       estirar a lo alto
//!  bits 2-4    alinear a lo ancho      (0 llenar, 1 inicio, 2 fin, 3 centro)
//!  bits 5-7    alinear a lo alto
//!  bits 8-23   ancho mínimo declarado  (0: el suyo)
//!  bits 24-39  alto mínimo declarado
//!  bit 40      el widget declaró su acomodo
//!  bit 64      es un contenedor que reparte
//!  bit 65      columna (si no, fila)
//!  bit 66      pareja: todos reciben la misma parte
//!  bits 72-87  separación entre uno y otro
//!  bits 88-103 margen, del borde a lo de adentro
//! ```
//!
//! ```text
//!  fila suelta, margen m, separación s          (el que se estira se queda con lo que sobra)
//!  ┌──────────────────────────────────────────────────────────┐
//!  │ m ┌───────┐ s ┌──────────────────────────┐ s ┌─────┐ m   │
//!  │   │ quieto│   │ se estira                │   │ fin │     │
//!  │   └───────┘   └──────────────────────────┘   └─────┘     │
//!  └──────────────────────────────────────────────────────────┘
//! ```

/// Cómo se ubica un widget en la parte que le tocó.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Alinear {
    /// Ocupa toda su parte.
    Llenar = 0,
    /// Su mínimo, al principio (arriba, o a la izquierda).
    Inicio = 1,
    /// Su mínimo, al final (abajo, o a la derecha).
    Fin = 2,
    /// Su mínimo, al medio.
    Centro = 3,
}

impl Alinear {
    const fn de(v: u128) -> Alinear {
        match v & 7 {
            1 => Alinear::Inicio,
            2 => Alinear::Fin,
            3 => Alinear::Centro,
            _ => Alinear::Llenar,
        }
    }
}

/// Cómo se porta un widget adentro de un contenedor que reparte.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Acomodo {
    /// Se queda con parte de lo que sobra a lo ancho (en una fila) o a lo alto (en una columna).
    pub estirar_ancho: bool,
    pub estirar_alto: bool,
    pub alinear_ancho: Alinear,
    pub alinear_alto: Alinear,
    /// Lo menos que mide; 0 = lo que dice el widget (su texto, su riel).
    pub minimo: (u16, u16),
}

/// El bit que dice que el widget declaró su acomodo.
const DECLARADO: u128 = 1 << 40;
/// Lo que ocupa el acomodo en la casilla (los bits 0 a 40).
const BITS_ACOMODO: u128 = (1 << 41) - 1;
/// El bit del contenedor que reparte.
const REPARTE: u128 = 1 << 64;

impl Acomodo {
    /// El de quien no dice nada: no se estira y llena su parte.
    pub const QUIETO: Acomodo = Acomodo { estirar_ancho: false, estirar_alto: false, alinear_ancho: Alinear::Llenar, alinear_alto: Alinear::Llenar, minimo: (0, 0) };

    /// Los bits de la casilla 31 (del 0 al 40).
    pub const fn bits(&self) -> u128 {
        self.estirar_ancho as u128
            | (self.estirar_alto as u128) << 1
            | (self.alinear_ancho as u128) << 2
            | (self.alinear_alto as u128) << 5
            | (self.minimo.0 as u128) << 8
            | (self.minimo.1 as u128) << 24
            | DECLARADO
    }

    /// El acomodo que guarda la casilla, si el widget lo declaró.
    pub const fn de(b: u128) -> Option<Acomodo> {
        if b & DECLARADO == 0 {
            return None;
        }
        Some(Acomodo {
            estirar_ancho: b & 1 != 0,
            estirar_alto: b & 2 != 0,
            alinear_ancho: Alinear::de(b >> 2),
            alinear_alto: Alinear::de(b >> 5),
            minimo: ((b >> 8) as u16, (b >> 24) as u16),
        })
    }
}

/// Hacia dónde reparte un contenedor.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Direccion {
    /// De izquierda a derecha.
    Fila = 0,
    /// De arriba abajo.
    Columna = 1,
}

/// Cómo reparte un contenedor su espacio.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Reparto {
    pub direccion: Direccion,
    /// Todos reciben la misma parte (si no, cada uno su mínimo y lo que sobra entre los que se
    /// estiran).
    pub pareja: bool,
    /// Entre uno y otro, y del borde a lo de adentro, en píxeles.
    pub separacion: u16,
    pub margen: u16,
}

impl Reparto {
    /// Los bits de la casilla 31 (del 64 al 103).
    pub const fn bits(&self) -> u128 {
        REPARTE | (self.direccion as u128) << 65 | (self.pareja as u128) << 66 | (self.separacion as u128) << 72 | (self.margen as u128) << 88
    }

    /// El reparto que guarda la casilla, si es un contenedor que reparte.
    pub const fn de(b: u128) -> Option<Reparto> {
        if b & REPARTE == 0 {
            return None;
        }
        Some(Reparto {
            direccion: if b & (1 << 65) != 0 { Direccion::Columna } else { Direccion::Fila },
            pareja: b & (1 << 66) != 0,
            separacion: (b >> 72) as u16,
            margen: (b >> 88) as u16,
        })
    }
}

/// Deja en la casilla solo la parte del acomodo (para cambiarla sin tocar la del reparto).
pub const fn sin_acomodo(b: u128) -> u128 {
    b & !BITS_ACOMODO
}

/// Cuántos hijos reparte un contenedor como mucho.
pub const MAX_HIJOS: usize = 16;

/// Por qué no se pudo repartir.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum NoEntra {
    /// El contenedor necesita al menos este ancho × alto (con su margen).
    Espacio(i64, i64),
    /// Más hijos que [`MAX_HIJOS`], o menos lugares que hijos.
    Hijos,
}

/// (largo, ancho) de un tamaño, según la dirección: en una fila el largo es el ancho.
const fn ejes(d: Direccion, (w, h): (i64, i64)) -> (i64, i64) {
    match d {
        Direccion::Fila => (w, h),
        Direccion::Columna => (h, w),
    }
}

/// Lo menos que necesita un contenedor para que entren todos sus hijos, de `minimos` cada uno.
pub fn minimo(r: &Reparto, minimos: &[(i64, i64)]) -> (i64, i64) {
    let n = minimos.len() as i64;
    let (mut largo, mut ancho, mut mayor) = (0, 0, 0);
    for &m in minimos {
        let (l, a) = ejes(r.direccion, m);
        largo += l;
        mayor = mayor.max(l);
        ancho = ancho.max(a);
    }
    if r.pareja {
        largo = mayor * n;
    }
    let (s, m) = (r.separacion as i64, r.margen as i64);
    let largo = largo + s * (n - 1).max(0) + 2 * m;
    ejes(r.direccion, (largo, ancho + 2 * m))
}

/// Dónde queda un widget en la parte (`desde`, `largo`) que le tocó, según cómo se alinea y lo
/// que mide (su mínimo).
const fn alinear(desde: i64, largo: i64, mide: i64, a: Alinear) -> (i64, i64) {
    let mide = if mide < largo { mide } else { largo };
    match a {
        Alinear::Llenar => (desde, largo),
        Alinear::Inicio => (desde, mide),
        Alinear::Fin => (desde + largo - mide, mide),
        Alinear::Centro => (desde + (largo - mide) / 2, mide),
    }
}

/// Reparte el `area` (x, y, ancho, alto) de un contenedor entre sus `hijos`, cada uno con su
/// acomodo y su mínimo, y deja en `lugares` el (x, y, ancho, alto) de cada uno. Si es pareja,
/// cada uno recibe la misma parte; si no, su mínimo y lo que sobra entre los que se estiran. Lo
/// que no se divide justo (un píxel o dos) va a los primeros. A lo ancho de la fila (o de la
/// columna) cada uno tiene todo el espacio y se alinea en él. Si no entran, lo dice.
pub fn repartir(r: &Reparto, hijos: &[Acomodo], minimos: &[(i64, i64)], area: [i64; 4], lugares: &mut [[i64; 4]]) -> Result<(), NoEntra> {
    let n = hijos.len();
    if n > MAX_HIJOS || minimos.len() != n || lugares.len() < n {
        return Err(NoEntra::Hijos);
    }
    if n == 0 {
        return Ok(());
    }
    let necesita = minimo(r, minimos);
    if area[2] < necesita.0 || area[3] < necesita.1 {
        return Err(NoEntra::Espacio(necesita.0, necesita.1));
    }
    let (s, m) = (r.separacion as i64, r.margen as i64);
    let (x0, y0) = (area[0] + m, area[1] + m);
    let (largo_total, ancho_total) = ejes(r.direccion, (area[2] - 2 * m, area[3] - 2 * m));
    let espacio = largo_total - s * (n as i64 - 1);
    let estira = |h: &Acomodo| match r.direccion {
        Direccion::Fila => h.estirar_ancho,
        Direccion::Columna => h.estirar_alto,
    };
    let mut partes = [0i64; MAX_HIJOS];
    if r.pareja {
        for (k, p) in partes[..n].iter_mut().enumerate() {
            *p = espacio / n as i64 + ((k as i64) < espacio % n as i64) as i64;
        }
    } else {
        let mut sobra = espacio;
        for (k, &mm) in minimos.iter().enumerate() {
            partes[k] = ejes(r.direccion, mm).0;
            sobra -= partes[k];
        }
        let estiran = hijos.iter().filter(|h| estira(h)).count() as i64;
        let mut k_estira = 0;
        for (k, h) in hijos.iter().enumerate() {
            if estiran > 0 && estira(h) {
                partes[k] += sobra / estiran + (k_estira < sobra % estiran) as i64;
                k_estira += 1;
            }
        }
    }
    let mut paso = 0;
    for (k, h) in hijos.iter().enumerate() {
        let (ml, ma) = ejes(r.direccion, minimos[k]);
        let (a_largo, a_ancho) = match r.direccion {
            Direccion::Fila => (h.alinear_ancho, h.alinear_alto),
            Direccion::Columna => (h.alinear_alto, h.alinear_ancho),
        };
        let (pl, ll) = alinear(paso, partes[k], ml, a_largo);
        let (pa, la) = alinear(0, ancho_total, ma, a_ancho);
        lugares[k] = match r.direccion {
            Direccion::Fila => [x0 + pl, y0 + pa, ll, la],
            Direccion::Columna => [x0 + pa, y0 + pl, la, ll],
        };
        paso += partes[k] + s;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LLENA: Acomodo = Acomodo { estirar_ancho: true, estirar_alto: true, ..Acomodo::QUIETO };

    #[test]
    fn la_fila_pareja_queda_igual_que_la_del_escritorio() {
        // La fila de tres botones de la biblioteca del escritorio, a 412 × 58 (leída por el
        // canal de accesibilidad): 12/122, 146/121, 279/121, de 34 de alto.
        let r = Reparto { direccion: Direccion::Fila, pareja: true, separacion: 12, margen: 12 };
        let mut l = [[0; 4]; 3];
        repartir(&r, &[LLENA; 3], &[(60, 34); 3], [0, 0, 412, 58], &mut l).expect("entra");
        assert_eq!(l, [[12, 12, 122, 34], [146, 12, 121, 34], [279, 12, 121, 34]]);
    }

    #[test]
    fn la_columna_es_la_fila_de_costado() {
        let r = Reparto { direccion: Direccion::Columna, pareja: true, separacion: 12, margen: 12 };
        let mut l = [[0; 4]; 3];
        repartir(&r, &[LLENA; 3], &[(34, 60); 3], [0, 0, 58, 412], &mut l).expect("entra");
        assert_eq!(l, [[12, 12, 34, 122], [12, 146, 34, 121], [12, 279, 34, 121]]);
    }

    #[test]
    fn suelta_reparte_lo_que_sobra_entre_los_que_se_estiran() {
        let r = Reparto { direccion: Direccion::Fila, pareja: false, separacion: 12, margen: 12 };
        let quieto_centro = Acomodo { alinear_alto: Alinear::Centro, ..Acomodo::QUIETO };
        let al_fin = Acomodo { estirar_ancho: true, alinear_ancho: Alinear::Fin, alinear_alto: Alinear::Centro, ..Acomodo::QUIETO };
        let estira = Acomodo { estirar_ancho: true, alinear_alto: Alinear::Centro, ..Acomodo::QUIETO };
        let hijos = [quieto_centro, estira, quieto_centro, al_fin];
        let minimos = [(100, 34), (160, 44), (110, 24), (50, 20)];
        let mut l = [[0; 4]; 4];
        // 640: espacio 640 − 24 − 36 = 580; mínimos 420; sobran 160, 80 a cada uno de los que
        // se estiran. Alto útil 44, todos al centro.
        repartir(&r, &hijos, &minimos, [0, 0, 640, 68], &mut l).expect("entra");
        assert_eq!(l, [[12, 17, 100, 34], [124, 12, 240, 44], [376, 22, 110, 24], [578, 24, 50, 20]]);
        // Sin nadie que se estire, lo que sobra queda al final.
        let mut l2 = [[0; 4]; 2];
        repartir(&r, &[Acomodo::QUIETO; 2], &[(50, 20); 2], [0, 0, 300, 44], &mut l2).expect("entra");
        assert_eq!(l2, [[12, 12, 50, 20], [74, 12, 50, 20]]);
    }

    #[test]
    fn si_no_entran_lo_dice_con_lo_que_necesita() {
        let r = Reparto { direccion: Direccion::Fila, pareja: true, separacion: 12, margen: 12 };
        let mut l = [[0; 4]; 3];
        assert_eq!(minimo(&r, &[(60, 34); 3]), (228, 58));
        assert_eq!(repartir(&r, &[LLENA; 3], &[(60, 34); 3], [0, 0, 227, 58], &mut l), Err(NoEntra::Espacio(228, 58)));
        assert_eq!(repartir(&r, &[LLENA; 3], &[(60, 34); 3], [0, 0, 300, 58], &mut l[..2]), Err(NoEntra::Hijos));
    }

    #[test]
    fn la_casilla_guarda_las_dos_tablas_sin_pisarse() {
        let a = Acomodo { estirar_ancho: true, estirar_alto: false, alinear_ancho: Alinear::Fin, alinear_alto: Alinear::Centro, minimo: (65535, 7) };
        let r = Reparto { direccion: Direccion::Columna, pareja: true, separacion: 300, margen: 65535 };
        let b = a.bits() | r.bits();
        assert_eq!(Acomodo::de(b), Some(a));
        assert_eq!(Reparto::de(b), Some(r));
        assert_eq!(Acomodo::de(sin_acomodo(b)), None);
        assert_eq!(Reparto::de(sin_acomodo(b)), Some(r));
        assert_eq!((Acomodo::de(0), Reparto::de(0)), (None, None), "sin declarar, nada");
    }
}
