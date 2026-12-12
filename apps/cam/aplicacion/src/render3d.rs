//! Vista sombreada de la pieza: un rayo por píxel (la cámara es ortográfica,
//! así que todos los rayos son paralelos) contra los prismas de la pieza. Lo
//! que se ve en cada píxel es la primera entrada al sólido = unión de los
//! salientes menos la de los cortes, así que los cortes quedan huecos de
//! verdad. Además de la imagen deja, por píxel, qué cara se ve: las aristas
//! salen de donde cambia la cara, y es lo que va a servir para elegir caras y
//! aristas con el ratón.

use crate::masa::{id_cara, sin_cuerpo, Extremo, Prisma, Solido, CARA_BISEL, LISTA_RECTA, LISTA_RECTA_LARGA, MAX_PRISMAS, P3, TRAMOS_RECTA, TRAMOS_RECTA_LARGA};
use componentes::vista::Camara;
use motor::q64::Q64;
use motor::Rect;

/// Cómo se ve la pieza en 3D.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EstiloVista {
    /// Sombreada con aristas visibles.
    Solido,
    /// Sombreada a medias, con todas las aristas (también las de atrás).
    Transparente,
    /// Solo aristas.
    Alambre,
}

type Borde = Extremo;

/// Lugar de trabajo de un rayo (se reutiliza de un píxel al otro).
pub struct Rayo {
    lista: [(Borde, Borde, u16); LISTA_RECTA],
    /// Los prismas que cruzan la fila de píxeles `fila`.
    en_fila: [u16; MAX_PRISMAS],
    n_fila: usize,
    /// (trazador, y) de esa fila (`None`: ninguna todavía).
    fila: Option<(usize, Q64)>,
}

impl Rayo {
    pub fn nuevo() -> Self {
        let b = Extremo { t: Q64::CERO, cara: 0 };
        Self { lista: [(b, b, 0); LISTA_RECTA], en_fila: [0; MAX_PRISMAS], n_fila: 0, fila: None }
    }
}

type V3 = P3;
const CERO: Q64 = Q64::CERO;
const UNO: Q64 = Q64::UNO;
fn punto(a: V3, b: V3) -> Q64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn normalizar(a: V3) -> V3 {
    let l = punto(a, a);
    if l <= CERO || l == UNO {
        // Ya mide 1 (las tapas de los planos): igual, sin raíz ni divisiones.
        return a;
    }
    let r = l.raiz();
    [a[0] / r, a[1] / r, a[2] / r]
}
fn fr(n: i64, d: i64) -> Q64 {
    Q64::de_fraccion(n, d)
}

/// El centro del píxel (columna o fila `k`): k + ½.
pub fn centro_px(k: i64) -> Q64 {
    Q64::de_entero(k) + Q64::MEDIO
}

/// Normal (en el mundo) de una cara de un prisma.
fn normal(sol: &Solido, pr: &Prisma, cara: u32, lado: usize) -> V3 {
    let l = match cara {
        0 => [CERO, CERO, -UNO],
        1 => [CERO, CERO, UNO],
        _ => {
            let pol = sol.poligono(pr);
            let (a, b) = (pol[lado], pol[(lado + 1) % pol.len()]);
            [b[1] - a[1], a[0] - b[0], CERO]
        }
    };
    normalizar(pr.marco.mundo_vec(l))
}

/// Resultado del trazado en un píxel: color y cara (0 = fondo).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Impacto {
    pub color: u32,
    /// Como [`crate::masa::id_cara`]; 0 si el rayo no toca la pieza.
    pub cara: u32,
    /// Dónde el rayo toca la pieza (más chico = más cerca; el mismo para todas las piezas).
    pub t: Q64,
}

/// La dirección de los rayos de la vista (la misma para todo el cuadro), en las coordenadas
/// de la pieza: para [`Solido::cargar_vista`] antes de trazar.
pub fn direccion_rayos(cam: &Camara, colocacion: Option<crate::masa::Marco>) -> V3 {
    let (_, _, h) = cam.ejes();
    let d = [-h.x, -h.y, -h.z];
    match colocacion {
        Some(c) => c.local_vec(d),
        None => d,
    }
}

/// Lo que se precalcula por cuadro: ejes de la cámara y cajas en pantalla.
pub struct Trazador<'a> {
    sol: &'a Solido,
    derecha: V3,
    arriba: V3,
    hacia: V3,
    luz: V3,
    objetivo: V3,
    escala: Q64,
    cx: Q64,
    cy: Q64,
    /// Caja en pantalla de cada prisma (x0, y0, x1, y1).
    cajas: [(Q64, Q64, Q64, Q64); MAX_PRISMAS],
    base: [Q64; 3],
    /// Cuerpos que no se dibujan (bit c = cuerpo c).
    pub ocultos: u16,
    /// Dónde está colocada la pieza (ensamblajes): de sus coordenadas al mundo.
    colocacion: Option<crate::masa::Marco>,
    /// Los inversos (1/d) de la dirección de los rayos (la misma en todo el cuadro), en las
    /// coordenadas de la pieza: para no dividir en cada píxel.
    inv_d: V3,
    /// 1 / escala (una división por cuadro, no dos por píxel).
    inv_escala: Q64,
}

impl<'a> Trazador<'a> {
    pub fn nuevo(sol: &'a Solido, cam: &Camara, area: Rect, base: [u8; 3]) -> Self {
        Self::colocado(sol, cam, area, base, None)
    }

    /// Como [`nuevo`](Self::nuevo), con la pieza colocada en `colocacion`.
    pub fn colocado(sol: &'a Solido, cam: &Camara, area: Rect, base: [u8; 3], colocacion: Option<crate::masa::Marco>) -> Self {
        let (r, u, h) = cam.ejes();
        let v = |x: motor::q64::Vector3| [x.x, x.y, x.z];
        let (derecha, arriba, hacia) = (v(r), v(u), v(h));
        let c = area.centro();
        let mut t = Self {
            sol,
            derecha,
            arriba,
            hacia,
            // Luz principal arriba a la izquierda del observador.
            luz: normalizar([
                hacia[0] + fr(3, 5) * arriba[0] - fr(2, 5) * derecha[0],
                hacia[1] + fr(3, 5) * arriba[1] - fr(2, 5) * derecha[1],
                hacia[2] + fr(3, 5) * arriba[2] - fr(2, 5) * derecha[2],
            ]),
            objetivo: [cam.objetivo.x, cam.objetivo.y, cam.objetivo.z],
            escala: cam.escala,
            cx: Q64::de_entero(c.x as i64),
            cy: Q64::de_entero(c.y as i64),
            cajas: [(CERO, CERO, CERO, CERO); MAX_PRISMAS],
            base: [Q64::de_entero(base[0] as i64), Q64::de_entero(base[1] as i64), Q64::de_entero(base[2] as i64)],
            ocultos: 0,
            colocacion,
            inv_d: [CERO; 3],
            inv_escala: if cam.escala == CERO { CERO } else { UNO / cam.escala },
        };
        t.inv_d = direccion_rayos(cam, colocacion).map(|x| if x == CERO { CERO } else { UNO / x });
        for (i, pr) in sol.prismas[..sol.n_prismas].iter().enumerate() {
            let mut caja = (Q64::MAX, Q64::MAX, Q64::MIN, Q64::MIN);
            for q in sol.poligono(pr) {
                for w in [pr.w0, pr.w1] {
                    let m = pr.marco.punto(*q, w);
                    let m = match t.colocacion {
                        Some(c) => c.punto3(m),
                        None => m,
                    };
                    let (x, y) = t.proyectar(m);
                    caja = (caja.0.min(x), caja.1.min(y), caja.2.max(x), caja.3.max(y));
                }
            }
            // Un bisel de un corte agranda el hueco alrededor: la caja crece en su medida.
            let extra = sol.biseles[..sol.n_biseles].iter().filter(|b| b.prisma as usize == i).map(|b| b.medida).fold(CERO, Q64::max) * t.escala;
            let m = UNO + extra * fr(3, 2);
            t.cajas[i] = (caja.0 - m, caja.1 - m, caja.2 + m, caja.3 + m);
        }
        t
    }

    fn proyectar(&self, p: V3) -> (Q64, Q64) {
        let v = [p[0] - self.objetivo[0], p[1] - self.objetivo[1], p[2] - self.objetivo[2]];
        (self.cx + punto(v, self.derecha) * self.escala, self.cy - punto(v, self.arriba) * self.escala)
    }

    /// Traza el rayo del píxel (x, y) (coordenadas de pantalla; el centro es k + ½).
    pub fn trazar(&self, x: Q64, y: Q64, rayo: &mut Rayo) -> Impacto {
        let fondo = Impacto { color: 0, cara: 0, t: Q64::MAX };
        let sol = self.sol;
        // Solo los prismas cuya caja cubre el píxel: primero los de la fila
        // (se buscan una vez por fila) y de esos, los de la columna.
        let fila = Some((self as *const Self as usize, y));
        if rayo.fila != fila {
            rayo.fila = fila;
            rayo.n_fila = 0;
            for (i, c) in self.cajas[..sol.n_prismas].iter().enumerate() {
                if y >= c.1 && y <= c.3 {
                    rayo.en_fila[rayo.n_fila] = i as u16;
                    rayo.n_fila += 1;
                }
            }
        }
        let en_fila = &rayo.en_fila[..rayo.n_fila];
        let algun_saliente = en_fila.iter().any(|&i| {
            let (c, p) = (&self.cajas[i as usize], &sol.prismas[i as usize]);
            x >= c.0 && x <= c.2 && !p.corte && !p.auxiliar
        });
        if !algun_saliente {
            return fondo;
        }
        // Rayo desde delante de la pieza hacia adentro.
        let (sx, sy) = ((x - self.cx) * self.inv_escala, (self.cy - y) * self.inv_escala);
        let lejos = Q64::de_entero(100_000);
        let o = [
            self.objetivo[0] + self.derecha[0] * sx + self.arriba[0] * sy + self.hacia[0] * lejos,
            self.objetivo[1] + self.derecha[1] * sx + self.arriba[1] * sy + self.hacia[1] * lejos,
            self.objetivo[2] + self.derecha[2] * sx + self.arriba[2] * sy + self.hacia[2] * lejos,
        ];
        let d = [-self.hacia[0], -self.hacia[1], -self.hacia[2]];
        // Pieza colocada: el rayo a sus coordenadas (el t no cambia: es un giro y un corrimiento).
        let (o, d) = match self.colocacion {
            Some(c) => (c.local(o), c.local_vec(d)),
            None => (o, d),
        };
        let mejor = match self.primera_entrada::<TRAMOS_RECTA>(o, d, x, en_fila, &mut rayo.lista) {
            Some(m) => m,
            None => self.primera_entrada_larga(o, d, x, en_fila),
        };
        let Some((t_impacto, i, borde, cuerpo)) = mejor else { return fondo };
        let pr = &sol.prismas[i];
        // Lado del polígono (para la normal): el primero de su grupo que el rayo cruza.
        let mut nm = if borde.cara & CARA_BISEL != 0 {
            // Superficie de un redondeo o chaflán.
            let (ol, dl) = (pr.marco.local(o), pr.marco.local_vec(d));
            let p = [ol[0] + dl[0] * borde.t, ol[1] + dl[1] * borde.t, ol[2] + dl[2] * borde.t];
            normalizar(pr.marco.mundo_vec(sol.normal_bisel((borde.cara & 0xFF) as usize, p)))
        } else {
            let lado = if borde.cara >= 2 { sol.lado_cruzado(i, o, d, borde.t) } else { 0 };
            normal(sol, pr, borde.cara, lado)
        };
        if let Some(c) = self.colocacion {
            nm = c.mundo_vec(nm);
        }
        if punto(nm, self.hacia) < CERO {
            nm = [-nm[0], -nm[1], -nm[2]];
        }
        let difusa = punto(nm, self.luz).max(CERO);
        let frente = punto(nm, self.hacia).max(CERO);
        let k = fr(28, 100) + fr(52, 100) * difusa + fr(25, 100) * frente;
        let c = |b: Q64| (b * k).min(Q64::de_entero(255)).piso().max(0) as u32;
        Impacto { color: (c(self.base[0]) << 16) | (c(self.base[1]) << 8) | c(self.base[2]), cara: id_cara(cuerpo, i, borde.cara), t: t_impacto }
    }

    #[cold]
    #[inline(never)]
    fn primera_entrada_larga(&self, o: V3, d: V3, x: Q64, en_fila: &[u16]) -> Option<(Q64, usize, Borde, usize)> {
        let b = Extremo { t: CERO, cara: 0 };
        let mut lista = [(b, b, 0u16); LISTA_RECTA_LARGA];
        self.primera_entrada::<TRAMOS_RECTA_LARGA>(o, d, x, en_fila, &mut lista).flatten()
    }

    /// Primera entrada del rayo a un cuerpo. `None` (el de afuera): no entró en `lista`.
    #[allow(clippy::type_complexity)]
    fn primera_entrada<const T: usize>(&self, o: V3, d: V3, x: Q64, en_fila: &[u16], lista: &mut [(Borde, Borde, u16)]) -> Option<Option<(Q64, usize, Borde, usize)>> {
        let sol = self.sol;
        let b0 = Extremo { t: CERO, cara: 0 };
        let mut tr = [(b0, b0); T];
        let mut n = 0;
        for &i in en_fila {
            let c = &self.cajas[i as usize];
            if x >= c.0 && x <= c.2 {
                let k = sol.tramos_recta_cerca(i as usize, o, d, self.inv_d, &mut tr)?;
                for &(a, b) in &tr[..k] {
                    if n == lista.len() {
                        return None;
                    }
                    lista[n] = (a, b, i);
                    n += 1;
                }
            }
        }
        let lista = &lista[..n];
        let nc = sol.cantidad_cuerpos();
        let corto = n <= LISTA_RECTA;
        // ¿En qué cuerpo está el punto t del rayo? (el primero que lo contiene)
        let cuerpo_en = |t: Q64| {
            let buscar = |dentro: &mut [u16]| {
                let mut m = 0;
                for &(a, b, i) in lista {
                    if a.t <= t && t < b.t {
                        dentro[m] = i;
                        m += 1;
                    }
                }
                (0..nc).find(|&c| self.ocultos & (1 << c) == 0 && sol.en_cuerpo(c, &dentro[..m]))
            };
            if corto { buscar(&mut [0u16; LISTA_RECTA]) } else { buscar(&mut [0u16; LISTA_RECTA_LARGA]) }
        };
        // Primera entrada a un cuerpo: el extremo de tramo más cercano tras el cual se está adentro.
        let mut mejor: Option<(Q64, usize, Borde, usize)> = None;
        for &(a, b, i) in lista {
            for candidato in [a, b] {
                if mejor.is_some_and(|(t, ..)| t <= candidato.t) {
                    continue;
                }
                let eps = fr(1, 1_000_000) * (UNO + candidato.t.abs());
                if let Some(c) = cuerpo_en(candidato.t + eps) {
                    mejor = Some((candidato.t, i as usize, candidato, c));
                }
            }
        }
        Some(mejor)
    }
}

/// Figura (grupo) del lado del polígono más cercano a donde el rayo del
/// píxel (x, y) toca la tapa `cara` (0 o 1) del prisma `i`: para saber qué
/// arista es la del contorno de una tapa.
pub fn grupo_en_tapa(sol: &Solido, cam: &Camara, area: Rect, x: Q64, y: Q64, i: usize, cara: u32) -> Option<u16> {
    let pr = sol.prismas.get(i).filter(|_| i < sol.n_prismas)?;
    let t = Trazador::nuevo(sol, cam, area, [0, 0, 0]);
    let (sx, sy) = ((x - t.cx) / t.escala, (t.cy - y) / t.escala);
    let o = [
        t.objetivo[0] + t.derecha[0] * sx + t.arriba[0] * sy,
        t.objetivo[1] + t.derecha[1] * sx + t.arriba[1] * sy,
        t.objetivo[2] + t.derecha[2] * sx + t.arriba[2] * sy,
    ];
    let d = [-t.hacia[0], -t.hacia[1], -t.hacia[2]];
    let (o, d) = (pr.marco.local(o), pr.marco.local_vec(d));
    let w = if cara == 0 { pr.w0 } else { pr.w1 };
    // Mirando de costado a la tapa: cualquier punto del rayo sirve (se usa el del plano de la vista).
    let s = if d[2].abs() < fr(1, 1_000_000_000) { CERO } else { (w - o[2]) / d[2] };
    let q = [o[0] + d[0] * s, o[1] + d[1] * s];
    let pol = sol.poligono(pr);
    let mut mejor = (Q64::MAX, 0usize);
    for k in 0..pol.len() {
        let (a, b) = (pol[k], pol[(k + 1) % pol.len()]);
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let l2 = ex * ex + ey * ey;
        let u = if l2 > CERO { (((q[0] - a[0]) * ex + (q[1] - a[1]) * ey) / l2).clamp(CERO, UNO) } else { CERO };
        let (dx, dy) = (a[0] + ex * u - q[0], a[1] + ey * u - q[1]);
        if dx * dx + dy * dy < mejor.0 {
            mejor = (dx * dx + dy * dy, k);
        }
    }
    Some(sol.grupos[pr.ini + mejor.1])
}

/// Como [`trazar_area`] con varias piezas: en cada píxel, la más cercana. El
/// número de pieza va en los bits altos de la cara (donde va el cuerpo).
pub fn trazar_area_varios(piezas: &[Option<Trazador>], area: Rect, paso: usize, color: &mut [u32], caras: &mut [u32]) {
    let (w, h) = (area.w as usize, area.h as usize);
    if color.len() < w * h || caras.len() < w * h {
        return;
    }
    let paso = paso.max(1);
    let mut rayo = Rayo::nuevo();
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let (px, py) = (centro_px(area.x as i64 + x as i64), centro_px(area.y as i64 + y as i64));
            let mut mejor = Impacto { color: 0, cara: 0, t: Q64::MAX };
            for (k, tr) in piezas.iter().enumerate() {
                let Some(tr) = tr else { continue };
                let im = tr.trazar(px, py, &mut rayo);
                if im.cara != 0 && im.t < mejor.t {
                    mejor = Impacto { cara: (k as u32) << 28 | sin_cuerpo(im.cara), ..im };
                }
            }
            for yy in y..(y + paso).min(h) {
                for xx in x..(x + paso).min(w) {
                    color[yy * w + xx] = mejor.color;
                    caras[yy * w + xx] = mejor.cara;
                }
            }
            x += paso;
        }
        y += paso;
    }
}

/// Traza el área entera en `color` e `caras` (filas de `ancho` píxeles,
/// relativas a la esquina del área). Con `paso` > 1 traza uno de cada
/// `paso`×`paso` píxeles y repite (para mover la vista con fluidez).
pub fn trazar_area(t: &Trazador, area: Rect, paso: usize, color: &mut [u32], caras: &mut [u32]) {
    let (w, h) = (area.w as usize, area.h as usize);
    if color.len() < w * h || caras.len() < w * h {
        return;
    }
    let paso = paso.max(1);
    let mut rayo = Rayo::nuevo();
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let im = t.trazar(centro_px(area.x as i64 + x as i64), centro_px(area.y as i64 + y as i64), &mut rayo);
            for yy in y..(y + paso).min(h) {
                for xx in x..(x + paso).min(w) {
                    color[yy * w + xx] = im.color;
                    caras[yy * w + xx] = im.cara;
                }
            }
            x += paso;
        }
        y += paso;
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::diseno::Plano;
    use motor::q64::Punto3;

    fn q(v: f64) -> Q64 {
        Q64((v * 18_446_744_073_709_551_616.0) as i128)
    }
    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> [crate::masa::P2; 4] {
        [[q(x0), q(y0)], [q(x1), q(y0)], [q(x1), q(y1)], [q(x0), q(y1)]]
    }
    /// El píxel en coordenadas de pantalla (los centros: k + ½).
    fn tr(t: &Trazador, x: f64, y: f64, r: &mut Rayo) -> Impacto {
        t.trazar(q(x), q(y), r)
    }

    fn caja_con_agujero() -> std::boxed::Box<Solido> {
        let mut s = Solido::nuevo();
        s.agregar(Plano::Superior, rect(0.0, 0.0, 100.0, 60.0).into_iter(), q(0.0), q(18.0), false);
        let hueco = (0..60).map(|k| {
            let a = std::f64::consts::TAU * k as f64 / 60.0;
            [q(30.0 + 10.0 * a.cos()), q(30.0 + 10.0 * a.sin())]
        });
        s.agregar(Plano::Superior, hueco, q(-1.0), q(19.0), true);
        s
    }

    #[test]
    fn desde_arriba_se_ve_la_tapa_y_el_agujero_hueco() {
        let s = caja_con_agujero();
        let mut cam = Camara::default();
        cam.superior();
        cam.objetivo = Punto3::new(Q64::de_entero(50), Q64::de_entero(30), Q64::CERO);
        cam.escala = Q64::de_entero(2);
        let area = Rect::new(0, 0, 400, 300);
        let t = Trazador::nuevo(&s, &cam, area, [160, 176, 200]);
        let mut r = Rayo::nuevo();
        // Centro de la placa (50, 30) → centro del área: la tapa de arriba del saliente 1.
        let im = tr(&t, 200.5, 150.5, &mut r);
        assert_eq!(im.cara, (1 << 16) | 1, "{im:?}");
        assert!(im.color != 0);
        // Centro del agujero (30, 30): 20 mm a la izquierda = 40 px. Pasante: no hay nada.
        let im = tr(&t, 160.5, 150.5, &mut r);
        assert_eq!(im.cara, 0, "{im:?}");
        // Fuera de la placa.
        assert_eq!(tr(&t, 5.5, 5.5, &mut r).cara, 0);
    }

    #[test]
    fn en_isometrica_se_ven_la_tapa_y_las_paredes_del_agujero() {
        let s = caja_con_agujero();
        let mut cam = Camara::default();
        cam.isometrica();
        cam.objetivo = Punto3::new(Q64::de_entero(50), Q64::de_entero(30), Q64::de_entero(9));
        cam.escala = Q64::de_entero(3);
        let area = Rect::new(0, 0, 600, 400);
        let t = Trazador::nuevo(&s, &cam, area, [160, 176, 200]);
        let mut color = std::vec![0u32; 600 * 400];
        let mut caras = std::vec![0u32; 600 * 400];
        trazar_area(&t, area, 1, &mut color, &mut caras);
        let hay = |p: u32, c: u32| caras.iter().any(|&x| x == (p << 16) | c);
        assert!(hay(1, 1), "tapa de arriba");
        assert!(caras.iter().any(|&x| x >> 16 == 1 && x & 0xFFFF >= 2), "paredes de la placa");
        assert!(caras.iter().any(|&x| x >> 16 == 2), "la pared del agujero (cara del corte) se ve");
        assert!(!hay(1, 0), "la tapa de abajo no se ve desde arriba");
    }

    #[test]
    fn la_vista_cargada_da_la_misma_imagen() {
        // Con la vista cargada cada píxel lee (p × d) en vez de calcularlo: las caras son las mismas.
        let mut s = caja_con_agujero();
        for vista in [0, 1, 2] {
            let mut cam = Camara::default();
            match vista {
                0 => cam.isometrica(),
                1 => cam.superior(),
                _ => {
                    cam.isometrica();
                    cam.orbitar(37, -11);
                }
            }
            cam.objetivo = Punto3::new(Q64::de_entero(50), Q64::de_entero(30), Q64::de_entero(9));
            cam.escala = Q64::de_entero(3);
            let area = Rect::new(0, 0, 400, 300);
            let (mut c0, mut k0) = (std::vec![0u32; 400 * 300], std::vec![0u32; 400 * 300]);
            let (mut c1, mut k1) = (std::vec![0u32; 400 * 300], std::vec![0u32; 400 * 300]);
            trazar_area(&Trazador::nuevo(&s, &cam, area, [160, 176, 200]), area, 1, &mut c0, &mut k0);
            s.cargar_vista(direccion_rayos(&cam, None));
            trazar_area(&Trazador::nuevo(&s, &cam, area, [160, 176, 200]), area, 1, &mut c1, &mut k1);
            let distintos = k0.iter().zip(&k1).filter(|(a, b)| a != b).count();
            assert_eq!(distintos, 0, "vista {vista}: {distintos} píxeles con otra cara");
            assert!(vista == 1 || k1.iter().any(|&c| c >> 16 == 2), "vista {vista}: se ve la pared del agujero");
        }
    }

    /// Medición (no es prueba): `cargo test --release -p cam medir_trazado -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn medir_trazado() {
        let mut s = caja_con_agujero();
        let mut cam = Camara::default();
        cam.isometrica();
        cam.objetivo = Punto3::new(Q64::de_entero(50), Q64::de_entero(30), Q64::de_entero(9));
        cam.escala = Q64::de_entero(8);
        let area = Rect::new(0, 0, 1200, 800);
        s.cargar_vista(direccion_rayos(&cam, None));
        let t = Trazador::nuevo(&s, &cam, area, [160, 176, 200]);
        let mut color = std::vec![0u32; 1200 * 800];
        let mut caras = std::vec![0u32; 1200 * 800];
        let t0 = std::time::Instant::now();
        trazar_area(&t, area, 1, &mut color, &mut caras);
        let dt = t0.elapsed();
        let llenos = caras.iter().filter(|&&c| c != 0).count();
        std::println!("trazado 1200×800: {dt:?}; {llenos} píxeles con pieza ({:?} por píxel)", dt / llenos.max(1) as u32);
        let mut a = Q64::de_fraccion(12345, 1000);
        let b = Q64::de_fraccion(-777, 1000);
        let t0 = std::time::Instant::now();
        for _ in 0..1_000_000 {
            a = core::hint::black_box(a) * core::hint::black_box(b) + Q64::UNO;
        }
        std::println!("mul: {:?}/op {a:?}", t0.elapsed() / 1_000_000);
        let t0 = std::time::Instant::now();
        for _ in 0..1_000_000 {
            a = core::hint::black_box(a) / core::hint::black_box(b) + Q64::de_entero(3);
        }
        std::println!("div: {:?}/op {a:?}", t0.elapsed() / 1_000_000);
        let t0 = std::time::Instant::now();
        let mut r2 = Q64::CERO;
        for k in 0..1_000_000i64 {
            r2 = r2 + core::hint::black_box(Q64::de_fraccion(k + 12345, 1000)).raiz();
        }
        std::println!("raíz: {:?}/op {r2:?}", t0.elapsed() / 1_000_000);
        let t0 = std::time::Instant::now();
        let mut r3 = Q64::CERO;
        for k in 0..1_000_000i64 {
            r3 = r3 + core::hint::black_box(Q64::de_fraccion(k + 12345, 1000)) / core::hint::black_box(Q64::de_fraccion(-777 - k, 1000));
        }
        std::println!("div real: {:?}/op {r3:?}", t0.elapsed() / 1_000_000);
        let mut r = Rayo::nuevo();
        let t0 = std::time::Instant::now();
        let mut n = 0;
        for k in 0..100_000 {
            n += t.trazar(centro_px(600 + (k % 7) as i64), centro_px(400), &mut r).cara as usize;
        }
        std::println!("un píxel en la tapa: {:?} {n}", t0.elapsed() / 100_000);
        let d = [-t.hacia[0], -t.hacia[1], -t.hacia[2]];
        let o = [Q64::de_entero(30), Q64::de_entero(30), Q64::de_entero(100)];
        let mut tr2 = [(crate::masa::Extremo { t: CERO, cara: 0 }, crate::masa::Extremo { t: CERO, cara: 0 }); 16];
        for i in 0..2 {
            let t0 = std::time::Instant::now();
            for _ in 0..100_000 {
                n += s.tramos_recta_cerca(i, core::hint::black_box(o), d, t.inv_d, &mut tr2).unwrap();
            }
            std::println!("tramos del prisma {i}: {:?} {n}", t0.elapsed() / 100_000);
        }
    }

    #[test]
    fn se_elige_la_cara_del_volumen_trescientos() {
        let mut s = Solido::nuevo();
        for k in 0..400 {
            let (x, y) = ((k % 20) as f64 * 10.0, (k / 20) as f64 * 10.0);
            s.agregar(Plano::Superior, rect(x, y, x + 6.0, y + 6.0).into_iter(), q(0.0), q(5.0), false);
        }
        let mut cam = Camara::default();
        cam.superior();
        // El 300: columna 0, fila 15.
        cam.objetivo = Punto3::new(Q64::de_entero(3), Q64::de_entero(153), Q64::CERO);
        cam.escala = Q64::de_entero(10);
        let t = Trazador::nuevo(&s, &cam, Rect::new(0, 0, 100, 100), [200, 200, 200]);
        let im = tr(&t, 50.5, 50.5, &mut Rayo::nuevo());
        assert_eq!((crate::masa::cuerpo_de_cara(im.cara), crate::masa::prisma_de_cara(im.cara), im.cara & 0xFFFF), (0, 301, 1));
    }

    #[test]
    fn el_chaflan_del_agujero_se_ve_alrededor_del_hueco() {
        use crate::masa::{Bisel, MAX_LADOS_BISEL};
        let mut s = Solido::nuevo();
        s.agregar(Plano::Superior, rect(0.0, 0.0, 100.0, 60.0).into_iter(), q(0.0), q(18.0), false);
        let hueco = (0..60).map(|k| {
            let a = std::f64::consts::TAU * k as f64 / 60.0;
            ([q(50.0 + 4.0 * a.cos()), q(30.0 + 4.0 * a.sin())], 7u16)
        });
        s.agregar_con_grupos(Plano::Superior, hueco, q(0.0), q(18.0), true);
        let mut g = [0u16; MAX_LADOS_BISEL];
        g[0] = 7;
        s.agregar_bisel(Bisel { prisma: 1, tapa: 1, medida: q(2.0), chaflan: true, grupos: g, n: 1 });
        let mut cam = Camara::default();
        cam.superior();
        cam.objetivo = Punto3::new(Q64::de_entero(50), Q64::de_entero(30), Q64::CERO);
        cam.escala = Q64::de_entero(10);
        let area = Rect::new(0, 0, 400, 300);
        let t = Trazador::nuevo(&s, &cam, area, [160, 176, 200]);
        let mut r = Rayo::nuevo();
        // (50,30) centro → (200,150). Esquina de la caja del agujero ± 2: (44.5, 24.5) → 55 px a la izquierda y abajo.
        // Centro: el hueco (no hay nada); a 5 mm del centro: el chaflán (del corte, prisma 2);
        // en la esquina de la caja del hueco y lejos: la tapa de la placa.
        assert_eq!(tr(&t, 200.5, 150.5, &mut r).cara, 0);
        assert_eq!(tr(&t, 250.5, 150.5, &mut r).cara, (2 << 16) | crate::masa::CARA_BISEL);
        assert_eq!(tr(&t, 145.5, 205.5, &mut r).cara, (1 << 16) | 1);
        assert_eq!(tr(&t, 50.5, 50.5, &mut r).cara, (1 << 16) | 1);
    }
}
