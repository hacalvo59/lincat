//! **La maya** (id `MAYA`, 0x42): el cubo desplegado como un lienzo
//! plano con toda la información, y una palabra de 64 bits que dice qué parte del lienzo va a
//! cada cara y cómo (LA-NORMA, 2 quater).
//!
//! - **El byte de cara** (como el ASCII, 7 + 1): 3 bits la cara, 2 el giro, 1 el espejo, 1 el
//!   sentido (adentro: corte; afuera: saliente), 1 el control.
//! - **La palabra de maya:** los 6 bytes (bits 0–47; el byte de la casilla i dice adónde va lo
//!   que se dibuja en la celda i del desplegado), el desplegado (bits 48–51) y el tamaño de la
//!   celda del lienzo, 2^k mm (bits 52–55).
//! - **La lectura:** los bits altos de la posición del lienzo eligen la celda (un corrimiento); los
//!   bajos son el lugar dentro de la cara, en mm. El byte dice la cara, el giro, el espejo y el
//!   sentido; la cara la lleva al bloque con su dado y su apoyo.
//!
//! Los 11 desplegados del cubo se pliegan solos (`plegar`, al compilar): la raíz es el frente y
//! cada celda vecina gira el marco 90° alrededor del borde compartido; dos celdas vecinas del
//! desplegado comparten su borde en el cubo.

/// Las caras.
pub mod cara {
    pub const ABAJO: u8 = 0;
    pub const IZQUIERDA: u8 = 1;
    pub const FRENTE: u8 = 2;
    pub const DERECHA: u8 = 3;
    pub const FONDO: u8 = 4;
    pub const ARRIBA: u8 = 5;
    pub const NOMBRES: [&str; 6] = ["abajo", "izquierda", "frente", "derecha", "fondo", "arriba"];
}

/// El byte de una cara: 3 bits la cara, 2 el giro, 1 el espejo, 1 el sentido, 1 el control.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ByteCara(pub u8);

impl ByteCara {
    pub const fn nuevo(cara: u8, giro: u8, espejo: bool, afuera: bool) -> ByteCara {
        ByteCara((cara & 7) | (giro & 3) << 3 | (espejo as u8) << 5 | (afuera as u8) << 6)
    }
    pub const fn cara(self) -> u8 {
        self.0 & 7
    }
    pub const fn giro(self) -> u8 {
        (self.0 >> 3) & 3
    }
    pub const fn espejo(self) -> bool {
        (self.0 >> 5) & 1 == 1
    }
    pub const fn afuera(self) -> bool {
        (self.0 >> 6) & 1 == 1
    }
}

/// Celdas del lienzo: 5 columnas × 4 filas (fila 0 abajo).
pub const NADA: u8 = 0xFF;
pub const COLUMNAS: i64 = 5;
pub const FILAS: i64 = 4;
const CELDAS_LIENZO: usize = (COLUMNAS * FILAS) as usize;

/// El marco de una cara en un desplegado: a qué eje va cada eje local (u, v, w), con qué signo,
/// dónde apoya (en lados del bloque: 0 o 1) y qué lados mide en u y en v. w < 0 es hacia adentro.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MarcoCara {
    pub eje: [u8; 3],
    pub signo: [i8; 3],
    pub apoyo: [u8; 3],
    pub lados_uv: [u8; 2],
}

/// **Los 11 desplegados del cubo** (los únicos hexominós que se pliegan en un cubo, de los 35):
/// sus celdas (columna, fila); la primera es la raíz, el frente. El 0 es la cruz.
pub const CELDAS: [[(i8, i8); 6]; 11] = [
    [(1, 1), (0, 1), (1, 0), (1, 2), (2, 1), (3, 1)], // .#... / #R##. / .#...  (la cruz)
    [(0, 1), (0, 0), (0, 2), (1, 1), (2, 1), (3, 1)], // #.... / R###. / #....
    [(1, 0), (0, 0), (2, 0), (2, 1), (3, 1), (4, 1)], // ..### / #R#..
    [(1, 1), (0, 0), (1, 0), (1, 2), (2, 1), (3, 1)], // .#... / .R##. / ##...
    [(2, 1), (0, 0), (1, 0), (1, 1), (2, 2), (3, 1)], // ..#.. / .#R#. / ##...
    [(0, 1), (0, 0), (1, 1), (2, 1), (2, 2), (3, 2)], // ..##. / R##.. / #....
    [(1, 1), (0, 0), (0, 1), (1, 2), (2, 1), (3, 1)], // .#... / #R##. / #....
    [(1, 0), (0, 0), (1, 1), (2, 1), (2, 2), (3, 2)], // ..##. / .##.. / #R...
    [(2, 1), (0, 0), (0, 1), (1, 1), (2, 2), (3, 1)], // ..#.. / ##R#. / #....
    [(0, 1), (0, 0), (1, 1), (2, 1), (3, 1), (3, 2)], // ...#. / R###. / #....
    [(1, 1), (0, 1), (1, 0), (2, 1), (2, 2), (3, 1)], // ..#.. / #R##. / .#...
];

/// Un desplegado plegado: en cada celda del lienzo, la cara que le toca (o `NADA`), y el marco de
/// cada cara.
#[derive(Copy, Clone, Debug)]
pub struct Desplegado {
    pub casillas: [u8; CELDAS_LIENZO],
    pub marcos: [MarcoCara; 6],
}

/// Una dirección: eje y signo.
#[derive(Copy, Clone)]
struct Dir {
    e: u8,
    s: i8,
}

const fn neg(d: Dir) -> Dir {
    Dir { e: d.e, s: -d.s }
}

const fn mas(o: [i8; 3], d: Dir) -> [i8; 3] {
    let mut o = o;
    o[d.e as usize] += d.s;
    o
}

/// La cara de una normal hacia afuera.
const fn cara_de(n: Dir) -> u8 {
    match (n.e, n.s) {
        (2, -1) => cara::ABAJO,
        (0, -1) => cara::IZQUIERDA,
        (1, -1) => cara::FRENTE,
        (0, 1) => cara::DERECHA,
        (1, 1) => cara::FONDO,
        _ => cara::ARRIBA,
    }
}

/// **Plegar un desplegado**: la raíz es el frente (u → +X, v → +Z, afuera −Y); al pasar a la celda
/// vecina, el marco gira 90° alrededor del borde compartido. Se calcula al compilar.
pub const fn plegar(cs: [(i8, i8); 6]) -> Desplegado {
    let mut hecho = [false; 6];
    let mut o = [[0i8; 3]; 6];
    let x = Dir { e: 0, s: 1 };
    let (mut u, mut v, mut n) = ([x; 6], [x; 6], [x; 6]);
    hecho[0] = true;
    v[0] = Dir { e: 2, s: 1 };
    n[0] = Dir { e: 1, s: -1 };
    let mut cambio = true;
    while cambio {
        cambio = false;
        let mut i = 0;
        while i < 6 {
            let mut j = 0;
            while hecho[i] && j < 6 {
                if !hecho[j] {
                    let (dc, dr) = (cs[j].0 - cs[i].0, cs[j].1 - cs[i].1);
                    let vecina = (dc == 1 || dc == -1) && dr == 0 || dc == 0 && (dr == 1 || dr == -1);
                    if vecina {
                        if dc == 1 {
                            o[j] = mas(o[i], u[i]);
                            (u[j], v[j], n[j]) = (neg(n[i]), v[i], u[i]);
                        } else if dc == -1 {
                            o[j] = mas(o[i], neg(n[i]));
                            (u[j], v[j], n[j]) = (n[i], v[i], neg(u[i]));
                        } else if dr == 1 {
                            o[j] = mas(o[i], v[i]);
                            (u[j], v[j], n[j]) = (u[i], neg(n[i]), v[i]);
                        } else {
                            o[j] = mas(o[i], neg(n[i]));
                            (u[j], v[j], n[j]) = (u[i], n[i], neg(v[i]));
                        }
                        hecho[j] = true;
                        cambio = true;
                    }
                }
                j += 1;
            }
            i += 1;
        }
    }
    let vacio = MarcoCara { eje: [0; 3], signo: [0; 3], apoyo: [0; 3], lados_uv: [0; 2] };
    let mut d = Desplegado { casillas: [NADA; CELDAS_LIENZO], marcos: [vacio; 6] };
    let mut k = 0;
    while k < 6 {
        let c = cara_de(n[k]);
        d.casillas[(cs[k].1 as i64 * COLUMNAS + cs[k].0 as i64) as usize] = c;
        d.marcos[c as usize] = MarcoCara {
            eje: [u[k].e, v[k].e, n[k].e],
            signo: [u[k].s, v[k].s, n[k].s],
            apoyo: [o[k][0] as u8, o[k][1] as u8, o[k][2] as u8],
            lados_uv: [u[k].e, v[k].e],
        };
        k += 1;
    }
    d
}

const fn plegar_todos() -> [Desplegado; 11] {
    let mut t = [plegar(CELDAS[0]); 11];
    let mut i = 1;
    while i < 11 {
        t[i] = plegar(CELDAS[i]);
        i += 1;
    }
    t
}

/// Los 11 desplegados, plegados al compilar.
pub const DESPLEGADOS: [Desplegado; 11] = plegar_todos();

/// La palabra de maya (64 bits).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Maya(pub u64);

impl Maya {
    pub const fn nueva(bytes: [ByteCara; 6], desplegado: u8, celda_bits: u8) -> Maya {
        let mut w = 0u64;
        let mut i = 0;
        while i < 6 {
            w |= (bytes[i].0 as u64) << (8 * i);
            i += 1;
        }
        Maya(w | ((desplegado as u64 & 0xF) << 48) | ((celda_bits as u64 & 0xF) << 52))
    }

    /// La maya de siempre: la cruz, cada celda en su cara, sin giro ni espejo, hacia adentro.
    pub const fn estandar(celda_bits: u8) -> Maya {
        let mut b = [ByteCara(0); 6];
        let mut i = 0;
        while i < 6 {
            b[i] = ByteCara::nuevo(i as u8, 0, false, false);
            i += 1;
        }
        Maya::nueva(b, 0, celda_bits)
    }

    pub const fn byte(self, casilla: u8) -> ByteCara {
        ByteCara((self.0 >> (8 * casilla as u64)) as u8)
    }
    /// La misma maya con otro byte en una casilla (alterar bits altera el maquinado).
    pub const fn con_byte(self, casilla: u8, b: ByteCara) -> Maya {
        let s = 8 * casilla as u64;
        Maya((self.0 & !(0xFF << s)) | ((b.0 as u64) << s))
    }
    pub const fn desplegado(self) -> u8 {
        ((self.0 >> 48) & 0xF) as u8
    }
    pub const fn celda_bits(self) -> u32 {
        ((self.0 >> 52) & 0xF) as u32
    }

    /// La casilla de byte de la celda (columna, fila) del desplegado, o `NADA`.
    pub const fn casilla(self, columna: i64, fila: i64) -> u8 {
        if columna < 0 || columna >= COLUMNAS || fila < 0 || fila >= FILAS {
            return NADA;
        }
        DESPLEGADOS[self.desplegado() as usize % 11].casillas[(fila * COLUMNAS + columna) as usize]
    }

    /// Dónde empieza en el lienzo la celda de una casilla (mm, Q64).
    pub fn origen(self, casilla: u8) -> Option<[i128; 2]> {
        let d = &DESPLEGADOS[self.desplegado() as usize % 11].casillas;
        let k = d.iter().position(|&c| c == casilla)? as i128;
        let paso = 1i128 << (64 + self.celda_bits());
        Some([(k % COLUMNAS as i128) * paso, (k / COLUMNAS as i128) * paso])
    }

    /// Las medidas (u, v en mm, Q64) de la cara que va en la celda de una casilla, para un bloque
    /// de `lados`: los dos lados del bloque que le tocan.
    pub fn medidas(self, casilla: u8, lados: [i128; 3]) -> [i128; 2] {
        let b = self.byte(casilla & 7);
        let m = &DESPLEGADOS[self.desplegado() as usize % 11].marcos[(b.cara() % 6) as usize];
        [lados[m.lados_uv[0] as usize], lados[m.lados_uv[1] as usize]]
    }

    /// **La lectura:** un punto del lienzo (u, v en mm; w la altura, < 0 hacia adentro) → el
    /// bloque de lados `lados`. Devuelve el punto y si cayó dentro de una cara.
    #[inline]
    pub fn leer(self, lados: [i128; 3], p: [i128; 3]) -> ([i128; 3], bool) {
        let k = 64 + self.celda_bits();
        let casilla = self.casilla((p[0] >> k) as i64, (p[1] >> k) as i64);
        let b = self.byte(casilla & 7);
        let m = &DESPLEGADOS[self.desplegado() as usize % 11].marcos[(b.cara() % 6) as usize];
        let mascara = (1i128 << k) - 1;
        let (mut u, mut v, mut w) = (p[0] & mascara, p[1] & mascara, p[2]);
        let (du, dv) = (lados[m.lados_uv[0] as usize], lados[m.lados_uv[1] as usize]);
        let dentro = casilla != NADA && u <= du && v <= dv;
        // Espejo y sentido: máscaras de bits.
        let me = -(b.espejo() as i128);
        u = ((u ^ me) - me) + (du & me);
        let ma = -(b.afuera() as i128);
        w = (w ^ ma) - ma;
        // El giro, alrededor del centro de la cara (90° y 270° en caras cuadradas).
        let giros = [(u, v), (du - v, u), (du - u, dv - v), (v, dv - u)];
        (u, v) = giros[b.giro() as usize];
        let local = [u, v, w];
        let mut q = [0i128; 3];
        for i in 0..3 {
            let e = m.eje[i] as usize;
            q[e] = if m.signo[i] > 0 { local[i] } else { -local[i] };
        }
        for (e, qe) in q.iter_mut().enumerate() {
            *qe += lados[e] * m.apoyo[e] as i128;
        }
        (q, dentro)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mm(v: i64) -> i128 {
        (v as i128) << 64
    }

    #[test]
    fn las_medidas_de_cada_cara() {
        let l = [mm(140), mm(100), mm(80)];
        let m = Maya::estandar(8);
        assert_eq!(m.medidas(cara::ARRIBA, l), [mm(140), mm(100)], "arriba: largo por ancho");
        assert_eq!(m.medidas(cara::FRENTE, l), [mm(140), mm(80)], "frente: largo por alto");
        assert_eq!(m.medidas(cara::IZQUIERDA, l)[1], mm(80));
        // La lectura de la esquina de la cara cae dentro; un poco más allá, afuera.
        for c in 0..6u8 {
            let o = m.origen(c).unwrap();
            let d = m.medidas(c, l);
            assert!(m.leer(l, [o[0] + d[0], o[1] + d[1], 0]).1, "cara {c}");
            assert!(!m.leer(l, [o[0] + d[0] + 1, o[1], 0]).1, "cara {c}");
        }
    }

    #[test]
    fn los_11_desplegados_se_pliegan() {
        let l = [mm(140), mm(100), mm(80)];
        for (d, celdas) in CELDAS.iter().enumerate() {
            let m = Maya::nueva([0, 1, 2, 3, 4, 5].map(|c| ByteCara::nuevo(c, 0, false, false)), d as u8, 8);
            let dsp = &DESPLEGADOS[d];
            // Las 6 caras, una vez cada una; los apoyos, esquinas del bloque.
            let mut vistas = [false; 6];
            for c in dsp.casillas.iter().filter(|&&c| c != NADA) {
                assert!(!vistas[*c as usize], "desplegado {d}: cara repetida");
                vistas[*c as usize] = true;
            }
            assert!(vistas.iter().all(|&v| v), "desplegado {d}: falta una cara");
            assert!(dsp.marcos.iter().all(|mc| mc.apoyo.iter().all(|&a| a <= 1)));
            // Cada borde compartido entre dos celdas vecinas cae en el mismo punto del bloque.
            let en = |c: (i8, i8), u: i128, v: i128| {
                let paso = 1i128 << 72;
                m.leer(l, [c.0 as i128 * paso + u, c.1 as i128 * paso + v, 0])
            };
            let lado = |c: (i8, i8)| {
                let mc = &dsp.marcos[dsp.casillas[(c.1 as i64 * COLUMNAS + c.0 as i64) as usize] as usize];
                (l[mc.lados_uv[0] as usize], l[mc.lados_uv[1] as usize])
            };
            let mut bordes = 0;
            for &a in celdas {
                for &b in celdas {
                    let (du, dv) = lado(a);
                    if (b.0 - a.0, b.1 - a.1) == (1, 0) {
                        for k in 0..=4 {
                            assert_eq!(en(a, du, dv * k / 4), en(b, 0, dv * k / 4), "desplegado {d}: {a:?} | {b:?}");
                        }
                        bordes += 1;
                    }
                    if (b.0 - a.0, b.1 - a.1) == (0, 1) {
                        for k in 0..=4 {
                            assert_eq!(en(a, du * k / 4, dv), en(b, du * k / 4, 0), "desplegado {d}: {a:?} / {b:?}");
                        }
                        bordes += 1;
                    }
                }
            }
            assert_eq!(bordes, 5, "desplegado {d}: 5 bordes plegados");
        }
    }

    #[test]
    fn la_cruz_plegada_es_la_de_siempre() {
        // Los marcos que se escribieron a mano para la cruz (antes de plegar los 11).
        let a_mano = [
            MarcoCara { eje: [0, 1, 2], signo: [1, -1, -1], apoyo: [0, 1, 0], lados_uv: [0, 1] },
            MarcoCara { eje: [1, 2, 0], signo: [-1, 1, -1], apoyo: [0, 1, 0], lados_uv: [1, 2] },
            MarcoCara { eje: [0, 2, 1], signo: [1, 1, -1], apoyo: [0, 0, 0], lados_uv: [0, 2] },
            MarcoCara { eje: [1, 2, 0], signo: [1, 1, 1], apoyo: [1, 0, 0], lados_uv: [1, 2] },
            MarcoCara { eje: [0, 2, 1], signo: [-1, 1, 1], apoyo: [1, 1, 0], lados_uv: [0, 2] },
            MarcoCara { eje: [0, 1, 2], signo: [1, 1, 1], apoyo: [0, 0, 1], lados_uv: [0, 1] },
        ];
        assert_eq!(DESPLEGADOS[0].marcos, a_mano);
    }

    #[test]
    fn la_cruz_se_pliega() {
        let m = Maya::estandar(8);
        let l = [mm(140), mm(100), mm(80)];
        // Cada borde compartido del desplegado cae en el mismo punto del bloque desde las dos
        // celdas: frente|derecha, derecha|fondo, fondo|izquierda (la vuelta), izquierda|frente,
        // frente|arriba, frente|abajo.
        let en = |casilla: u8, u: i128, v: i128| {
            let o = m.origen(casilla).unwrap();
            m.leer(l, [o[0] + u, o[1] + v, 0]).0
        };
        for z in [0, 37, 80] {
            assert_eq!(en(2, mm(140), mm(z)), en(3, 0, mm(z)), "frente | derecha");
            assert_eq!(en(3, mm(100), mm(z)), en(4, 0, mm(z)), "derecha | fondo");
            assert_eq!(en(4, mm(140), mm(z)), en(1, 0, mm(z)), "fondo | izquierda (cierra la vuelta)");
            assert_eq!(en(1, mm(100), mm(z)), en(2, 0, mm(z)), "izquierda | frente");
        }
        for x in [0, 55, 140] {
            assert_eq!(en(2, mm(x), mm(80)), en(5, mm(x), 0), "frente | arriba");
            assert_eq!(en(2, mm(x), 0), en(0, mm(x), mm(100)), "frente | abajo");
        }
    }

    #[test]
    fn el_byte_altera_con_bits() {
        let l = [mm(140), mm(140), mm(140)];
        let m = Maya::estandar(8);
        let o = m.origen(2).unwrap();
        let p = [o[0] + mm(15), o[1] + mm(20), mm(-3)];
        assert_eq!(m.leer(l, p), ([mm(15), mm(3), mm(20)], true), "frente, 3 mm adentro");
        let giro = m.con_byte(2, ByteCara::nuevo(cara::FRENTE, 1, false, false));
        assert_eq!(giro.leer(l, p).0, [mm(140 - 20), mm(3), mm(15)], "girado 90°");
        let espejo = m.con_byte(2, ByteCara::nuevo(cara::FRENTE, 0, true, false));
        assert_eq!(espejo.leer(l, p).0, [mm(140 - 15), mm(3), mm(20)], "espejado");
        let afuera = m.con_byte(2, ByteCara::nuevo(cara::FRENTE, 0, false, true));
        assert_eq!(afuera.leer(l, p).0, [mm(15), mm(-3), mm(20)], "saliente: hacia afuera");
        let fondo = m.con_byte(2, ByteCara::nuevo(cara::FONDO, 0, false, false));
        assert_eq!(fondo.leer(l, p).0, [mm(140 - 15), mm(140 - 3), mm(20)], "llevado al fondo");
    }
}
