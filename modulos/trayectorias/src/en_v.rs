//! El G-code del tallado en V: la fresa en V sigue la línea del medio de los contornos cerrados
//! (módulo `relieve::en_v`) y baja según el ancho de la figura; donde la figura es más ancha que
//! lo que la fresa talla al tope, el fondo queda plano y se recorre con vueltas desde la pared.
//!
//! La rejilla solo dice por dónde pasar: la profundidad de cada punto escrito sale de la
//! distancia exacta del punto a las rectas y arcos del dibujo.
//!
//! El dibujo llega ya corrido al cero de pieza (como en todo el generador).

use crate::generador::{ErrorGenerar, Escritor, ParametrosCorte};
use dibujo::contorno::{Contorno, Elemento, Figura};
use motor::q64::{Punto2, Q64};
use relieve::en_v::{largo_trabajo, LineaMedia, Profundidad};
use relieve::pasadas::Mov;
use relieve::Rejilla;

/// La celda más chica (mm).
pub const CELDA_MIN: Q64 = Q64::de_fraccion(1, 20);
/// La celda más grande que se acepta (mm): más grande, la línea del medio sería muy gruesa.
pub const CELDA_MAX: Q64 = Q64::de_fraccion(1, 2);
/// Vértices de un contorno, como mucho, después de partir los arcos.
pub const MAX_PUNTOS: usize = 2048;

/// La memoria del tallado en V (la da quien llama): una celda por elemento de `dist`, `rasgo` y
/// `marca`, y el trabajo de una fila ([`largo_trabajo`] del lado más largo).
pub struct MemoriaV<'a> {
    pub dist: &'a mut [i64],
    pub rasgo: &'a mut [u32],
    pub marca: &'a mut [u8],
    pub trabajo: &'a mut [i64],
}

impl MemoriaV<'_> {
    fn celdas(&self) -> usize {
        self.dist.len().min(self.rasgo.len()).min(self.marca.len())
    }
}

/// Lo que dejó el tallado: caminos por el medio y vueltas del fondo plano.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct TalladoV {
    pub caminos: u32,
    pub vueltas: u32,
}

/// Escribe el tallado en V de los contornos cerrados `contornos` (tramos de `elementos`) con una
/// fresa de punta cónica (`tan_medio` = tangente de medio ángulo). La profundidad de la
/// operación es el tope: lo que pide más queda plano a esa profundidad, con vueltas cada
/// `paso_lateral` (0 = de fábrica: un décimo del diámetro). Nunca baja más que la parte cónica
/// de la fresa.
pub fn tallar_v<F: FnMut(&[u8])>(elementos: &[Elemento], contornos: &[Contorno], tan_medio: Q64, paso_lateral: Q64, p: &ParametrosCorte, m: &mut MemoriaV, w: &mut Escritor<F>) -> Result<TalladoV, ErrorGenerar> {
    if p.diametro <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("el tallado en V necesita una fresa con diámetro"));
    }
    if tan_medio <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("el tallado en V necesita una fresa con punta cónica (en V)"));
    }
    if p.profundidad <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("el tallado en V necesita una profundidad (el tope)"));
    }
    if paso_lateral < Q64::CERO {
        return Err(ErrorGenerar::Parametro("el paso lateral del tallado en V no puede ser negativo"));
    }
    let pendiente = Q64::UNO / tan_medio;
    // Hasta donde la fresa es cónica: más abajo cortaría el cuerpo y ensancharía la V.
    let tope = p.profundidad.min(p.diametro.mul(Q64::MEDIO).mul(pendiente));
    let cerrados = || contornos.iter().filter(|c| c.cerrado && c.n > 0);
    // La caja de los contornos.
    let mut caja: Option<(Punto2, Punto2)> = None;
    let mut sumar_caja = |q: Punto2| {
        caja = Some(match caja {
            None => (q, q),
            Some((a, b)) => (Punto2::new(a.x.min(q.x), a.y.min(q.y)), Punto2::new(b.x.max(q.x), b.y.max(q.y))),
        })
    };
    for c in cerrados() {
        for e in &elementos[c.ini as usize..(c.ini + c.n) as usize] {
            match e.figura {
                Figura::Linea { a, b } => {
                    sumar_caja(a);
                    sumar_caja(b);
                }
                Figura::Arco { c, r, .. } => {
                    sumar_caja(Punto2::new(c.x - r, c.y - r));
                    sumar_caja(Punto2::new(c.x + r, c.y + r));
                }
            }
        }
    }
    let Some((a, b)) = caja else { return Err(ErrorGenerar::Parametro("el tallado en V necesita contornos cerrados en su capa")) };
    let r = rejilla(a, b, m.celdas())?;
    if m.trabajo.len() < largo_trabajo(r.nx.max(r.ny)) {
        return Err(ErrorGenerar::DemasiadoComplejo("no alcanza la memoria del tallado en V"));
    }
    let mut lm = LineaMedia::nueva(r, m.dist, m.rasgo, m.marca, m.trabajo).map_err(|_| ErrorGenerar::DemasiadoComplejo("no alcanza la memoria del tallado en V"))?;
    let mut pol = [Punto2::ORIGEN; MAX_PUNTOS];
    for c in cerrados() {
        let n = poligono(&elementos[c.ini as usize..(c.ini + c.n) as usize], r.paso.div_entero(4), &mut pol)?;
        if n >= 3 {
            lm.sumar(&pol[..n]).map_err(|_| ErrorGenerar::DemasiadoComplejo("un contorno del tallado en V cruza demasiadas veces una fila"))?;
        }
    }
    lm.medir();
    let distancia = |q: Punto2, cota: Q64| {
        let mut mejor = cota;
        for c in cerrados() {
            for e in &elementos[c.ini as usize..(c.ini + c.n) as usize] {
                mejor = mejor.min(distancia_figura(&e.figura, q, mejor));
            }
        }
        mejor
    };
    let prof = Profundidad { pendiente, tope, distancia };
    let superficie = p.z_superficie;
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    let mut mov = |x: Mov| match x {
        Mov::Retirar => {
            w.texto("G0").palabra('Z', p.z_seguro).fin();
        }
        Mov::Ir(q) => {
            w.texto("G0").palabra('X', q.x).palabra('Y', q.y).fin();
        }
        Mov::Bajar(h) => {
            let z = superficie + h;
            if let Some(za) = p.z_avance.filter(|&za| za > z && za < p.z_seguro) {
                w.texto("G0").palabra('Z', za).fin();
            }
            w.texto("G1").palabra('Z', z).avance(p.avance_z).fin();
        }
        Mov::Cortar(q, h) => {
            w.texto("G1").palabra('X', q.x).palabra('Y', q.y).palabra('Z', superficie + h).avance(p.avance).fin();
        }
    };
    let mut t = TalladoV::default();
    // El fondo plano primero (de la pared hacia adentro), después el medio.
    let pared = tope.mul(tan_medio);
    let paso = if paso_lateral > Q64::CERO { paso_lateral } else { p.diametro.div_entero(10) }.max(r.paso);
    let mayor = lm.mayor_distancia();
    let mut nivel = pared;
    while nivel < mayor {
        t.vueltas += lm.recorrer_nivel(nivel, &prof, &mut mov).map_err(|_| ErrorGenerar::Parametro("el tallado en V no pudo recorrer el fondo"))?;
        nivel = nivel + paso;
    }
    t.caminos = lm.recorrer_medio(&prof, &mut mov).map_err(|_| ErrorGenerar::Parametro("el tallado en V no pudo recorrer la línea del medio"))?;
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    Ok(t)
}

/// La rejilla de la caja `a`…`b` (más dos celdas de borde) con la celda más chica que entra en
/// `celdas`, de a centésimas.
fn rejilla(a: Punto2, b: Punto2, celdas: usize) -> Result<Rejilla, ErrorGenerar> {
    let grande = ErrorGenerar::DemasiadoComplejo("la figura es demasiado grande para la memoria del tallado en V");
    if celdas == 0 {
        return Err(grande);
    }
    // Con la celda más grande posible, el borde es de dos celdas: se cuenta con él.
    let borde = CELDA_MAX + CELDA_MAX;
    let (ancho, alto) = (b.x - a.x + borde + borde, b.y - a.y + borde + borde);
    let por_cantidad = (ancho.mul(alto) / Q64::de_entero(celdas as i64)).raiz();
    let por_lado = ancho.max(alto) / Q64::de_entero(relieve::MAX_LADO as i64);
    let celda = CELDA_MIN.max(por_cantidad).max(por_lado);
    let centesimas = -(-(celda.mul(Q64::de_entero(100)))).piso();
    let paso = Q64::de_fraccion(centesimas, 100);
    if paso > CELDA_MAX {
        return Err(grande);
    }
    let borde = paso + paso;
    let r = Rejilla::cubrir(Punto2::new(a.x - borde, a.y - borde), Punto2::new(b.x + borde, b.y + borde), paso).map_err(|_| grande)?;
    if r.celdas() > celdas {
        return Err(grande);
    }
    Ok(r)
}

/// Los vértices del contorno (los arcos partidos en cuerdas que se apartan menos de `flecha`).
fn poligono(tramo: &[Elemento], flecha: Q64, out: &mut [Punto2; MAX_PUNTOS]) -> Result<usize, ErrorGenerar> {
    let mucho = ErrorGenerar::DemasiadoComplejo("un contorno del tallado en V tiene demasiados vértices");
    let mut n = 0;
    let mut poner = |q: Punto2, n: &mut usize| {
        if *n == MAX_PUNTOS {
            return Err(mucho);
        }
        out[*n] = q;
        *n += 1;
        Ok(())
    };
    for e in tramo {
        poner(e.figura.inicio(), &mut n)?;
        if let Figura::Arco { c, r, ang, barrido } = e.figura {
            if r <= Q64::CERO {
                continue;
            }
            // El ángulo de cada cuerda: √(8 · flecha / r) (como mucho medio radián).
            let paso = (Q64::de_entero(8).mul(flecha) / r).raiz().min(Q64::MEDIO).max(Q64::de_fraccion(1, 10_000));
            let k = -(-(barrido.abs() / paso)).piso();
            let k = k.max(1);
            if k as usize >= MAX_PUNTOS {
                return Err(ErrorGenerar::DemasiadoComplejo("un arco del tallado en V tiene demasiados vértices"));
            }
            for m in 1..k {
                poner(c.polar(r, ang + barrido.mul(Q64::de_fraccion(m, k))), &mut n)?;
            }
        }
    }
    Ok(n)
}

/// La distancia de `q` a la figura (o `mejor` si seguro queda más lejos que eso).
fn distancia_figura(f: &Figura, q: Punto2, mejor: Q64) -> Q64 {
    match *f {
        Figura::Linea { a, b } => {
            if q.x < a.x.min(b.x) - mejor || q.x > a.x.max(b.x) + mejor || q.y < a.y.min(b.y) - mejor || q.y > a.y.max(b.y) + mejor {
                return mejor;
            }
            let (u, v) = (Punto2::new(b.x - a.x, b.y - a.y), Punto2::new(q.x - a.x, q.y - a.y));
            let l2 = u.punto(&u);
            let t = if l2 <= Q64::CERO { Q64::CERO } else { (u.punto(&v) / l2).max(Q64::CERO).min(Q64::UNO) };
            q.distancia(&Punto2::new(a.x + u.x.mul(t), a.y + u.y.mul(t)))
        }
        Figura::Arco { c, r, ang, barrido } => {
            if q.x < c.x - r - mejor || q.x > c.x + r + mejor || q.y < c.y - r - mejor || q.y > c.y + r + mejor {
                return mejor;
            }
            let dc = q.distancia(&c);
            // ¿El ángulo de q cae dentro del barrido?
            let mut rel = Punto2::new(q.x - c.x, q.y - c.y).angulo() - ang;
            if barrido < Q64::CERO {
                rel = -rel;
            }
            while rel < Q64::CERO {
                rel = rel + Q64::TAU;
            }
            while rel >= Q64::TAU {
                rel = rel - Q64::TAU;
            }
            if rel <= barrido.abs() || dc <= Q64::CERO {
                (dc - r).abs()
            } else {
                q.distancia(&f.inicio()).min(q.distancia(&f.fin()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::generador::escritor;
    use dibujo::contorno::{encadenar, TOLERANCIA_UNION};
    use fijos::nombre::Nombre;
    use std::string::String;
    use std::vec;
    use std::vec::Vec;

    fn linea(a: (i64, i64), b: (i64, i64)) -> Elemento {
        Elemento { figura: Figura::Linea { a: Punto2::de_enteros(a.0, a.1), b: Punto2::de_enteros(b.0, b.1) }, capa: Nombre::VACIO, entidad: 0 }
    }

    fn circulo(c: (i64, i64), r: i64) -> Elemento {
        Elemento { figura: Figura::Arco { c: Punto2::de_enteros(c.0, c.1), r: Q64::de_entero(r), ang: Q64::CERO, barrido: Q64::TAU }, capa: Nombre::VACIO, entidad: 0 }
    }

    fn generar(e: &mut [Elemento], celdas: usize, prof: Q64, tan: Q64) -> (Result<TalladoV, ErrorGenerar>, String) {
        let mut cs = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
        let nc = encadenar(e, &mut cs, TOLERANCIA_UNION);
        let (mut d, mut g, mut m, mut t) = (vec![0i64; celdas], vec![0u32; celdas], vec![0u8; celdas], vec![0i64; largo_trabajo(relieve::MAX_LADO)]);
        let mut mem = MemoriaV { dist: &mut d, rasgo: &mut g, marca: &mut m, trabajo: &mut t };
        let p = ParametrosCorte { diametro: Q64::de_entero(12), profundidad: prof, decimales: 3, ..ParametrosCorte::default() };
        let mut s = String::new();
        let mut w = escritor(|l: &[u8]| s.push_str(core::str::from_utf8(l).unwrap()), 3);
        let r = tallar_v(e, &cs[..nc], tan, Q64::CERO, &p, &mut mem, &mut w);
        drop(w);
        (r, s)
    }

    fn valores(s: &str, c: char) -> Vec<f64> {
        s.lines().filter_map(|l| l.split(' ').find(|w| w.starts_with(c))).map(|w| w[1..].parse().unwrap()).collect()
    }

    #[test]
    fn letra_o_con_arcos() {
        // Una «O»: círculo de 16 con hueco de 10, fresa de 90° (tan ½ = 1), tope 5.
        let mut e = vec![circulo((20, 20), 16), circulo((20, 20), 10)];
        let (r, s) = generar(&mut e, 1 << 20, Q64::de_entero(5), Q64::UNO);
        let t = r.unwrap();
        assert_eq!(t, TalladoV { caminos: 1, vueltas: 0 }, "una vuelta por el medio, sin fondo plano");
        // Por el medio (radio 13) a 3 de hondo (la celda de la rejilla puede quedar hasta media
        // celda al costado del medio: ahí la distancia exacta es un poco menos).
        let (xs, ys, zs) = (valores(&s, 'X'), valores(&s, 'Y'), valores(&s, 'Z'));
        let cortes: Vec<f64> = zs.iter().copied().filter(|&z| z < 0.0).collect();
        assert!(cortes.len() > 20);
        assert!(cortes.iter().all(|&z| z >= -3.0 && z <= -2.94), "hondo 3: {cortes:?}");
        for (x, y) in xs.iter().zip(&ys) {
            let rr = ((x - 20.0).powi(2) + (y - 20.0).powi(2)).sqrt();
            assert!((rr - 13.0).abs() < 0.2, "radio {rr}");
        }
    }

    #[test]
    fn cuadrado_con_fondo_plano() {
        // Un cuadrado de 20 con tope 2: la V llega a 2 a 2 mm de la pared y adentro es plano.
        let mut e = vec![linea((0, 0), (20, 0)), linea((20, 0), (20, 20)), linea((20, 20), (0, 20)), linea((0, 20), (0, 0))];
        let (r, s) = generar(&mut e, 1 << 18, Q64::de_entero(2), Q64::UNO);
        let t = r.unwrap();
        // Vueltas cada 1,2 mm (un décimo de Ø12) de 2 a 10: 7; y el medio (diagonales).
        assert_eq!(t.vueltas, 7);
        assert!(t.caminos >= 1);
        let zs = valores(&s, 'Z');
        assert!(zs.iter().all(|&z| z >= -2.0 - 1e-9), "nada debajo del tope");
        assert!(zs.iter().any(|&z| z == -2.0));
        // Ningún punto se pasa: |Z| ≤ distancia al borde (fresa de 90°).
        let (xs, ys) = (valores(&s, 'X'), valores(&s, 'Y'));
        for l in s.lines().filter(|l| l.starts_with("G1 X")) {
            let v = |c: char| l.split(' ').find(|w| w.starts_with(c)).map(|w| w[1..].parse::<f64>().unwrap()).unwrap();
            let (x, y, z) = (v('X'), v('Y'), v('Z'));
            let d = x.min(20.0 - x).min(y).min(20.0 - y);
            assert!(-z <= d + 0.002, "se pasa en ({x}, {y}): {z} con {d}");
        }
        assert!(xs.iter().chain(&ys).all(|&v| (0.0..=20.0).contains(&v)));
    }

    #[test]
    fn errores_y_tope_de_la_fresa() {
        let mut e = vec![circulo((10, 10), 8)];
        assert!(matches!(generar(&mut e.clone(), 1 << 16, Q64::de_entero(3), Q64::CERO).0, Err(ErrorGenerar::Parametro(_))), "sin V");
        assert!(matches!(generar(&mut e.clone(), 1 << 16, Q64::CERO, Q64::UNO).0, Err(ErrorGenerar::Parametro(_))), "sin profundidad");
        assert!(matches!(generar(&mut e.clone(), 100, Q64::de_entero(3), Q64::UNO).0, Err(ErrorGenerar::DemasiadoComplejo(_))), "poca memoria");
        let mut abierta = vec![linea((0, 0), (10, 0))];
        assert!(matches!(generar(&mut abierta, 1 << 16, Q64::de_entero(3), Q64::UNO).0, Err(ErrorGenerar::Parametro(_))), "sin contornos cerrados");
        // Fresa de Ø12 y 30° (tan ½ ≈ 0,268): su cono llega a 6 / 0,268 ≈ 22,4; con tope 50, el
        // círculo de 8 pide 8 / 0,268 ≈ 29,9 en el centro: queda en 22,4.
        let tan = Q64::de_fraccion(26795, 100_000);
        let (r, s) = generar(&mut e, 1 << 18, Q64::de_entero(50), tan);
        r.unwrap();
        let minimo = valores(&s, 'Z').into_iter().fold(f64::MAX, f64::min);
        assert!((minimo + 6.0 / 0.26795).abs() < 0.01, "{minimo}");
    }

    #[test]
    fn distancias_exactas() {
        let l = Figura::Linea { a: Punto2::de_enteros(0, 0), b: Punto2::de_enteros(10, 0) };
        assert_eq!(distancia_figura(&l, Punto2::de_enteros(5, 3), Q64::de_entero(100)), Q64::de_entero(3));
        assert_eq!(distancia_figura(&l, Punto2::de_enteros(13, 4), Q64::de_entero(100)), Q64::de_entero(5));
        assert_eq!(distancia_figura(&l, Punto2::de_enteros(5, 3), Q64::de_entero(2)), Q64::de_entero(2), "lejos: queda la cota");
        // Un cuarto de arco de radio 5 de 0° a 90°.
        let a = Figura::Arco { c: Punto2::ORIGEN, r: Q64::de_entero(5), ang: Q64::CERO, barrido: Q64::PI.mul(Q64::MEDIO) };
        assert!((distancia_figura(&a, Punto2::de_enteros(3, 4).escalar(Q64::de_entero(2)), Q64::de_entero(100)) - Q64::de_entero(5)).abs() < Q64::de_fraccion(1, 1_000_000));
        // Afuera del barrido: a la punta más cercana (5, 0).
        assert!((distancia_figura(&a, Punto2::de_enteros(5, -3), Q64::de_entero(100)) - Q64::de_entero(3)).abs() < Q64::de_fraccion(1, 1_000_000));
    }
}
