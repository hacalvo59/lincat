//! Resolutor de restricciones.
//!
//! Las incógnitas son las coordenadas de los puntos no anclados y los radios
//! de los círculos; las ecuaciones, los residuos de las restricciones (más
//! |b−c| = |a−c| de cada arco). El croquis se parte en grupos independientes
//! (las restricciones que comparten incógnitas) y cada grupo se resuelve con
//! Gauss-Newton amortiguado (Levenberg–Marquardt) en su forma de **mínima
//! norma**: δ = −Jᵀ(JJᵀ + λI)⁻¹ f. Así, cuando sobran grados de libertad, la
//! geometría se mueve lo menos posible (lo que se espera al dibujar).
//!
//! **Todo en Q64** (2026-12-07, antes Q32): los residuos (los de
//! [`crate::restriccion`]), el jacobiano **analítico** (las derivadas exactas de
//! [`crate::derivadas`]: sin paso), JJᵀ, Cholesky, las sustituciones y el rango. Los valores van
//! en Q64; las sumas de productos se acumulan exactas en 256 bits (`Ancho`) y se redondean una
//! vez. Si algo no entra, el paso se rechaza y se amortigua más (como
//! cuando la matriz no es definida positiva).
//!
//! Después de resolver, el análisis calcula el rango del jacobiano: cuántos
//! grados de libertad quedan y qué puntos y radios quedaron totalmente
//! definidos (los que no se mueven en ninguna dirección del núcleo de J).

#[cfg(test)]
extern crate std;
use crate::derivadas::{de_arco, Derivadas, EJE_RADIO};
use crate::restriccion::nodo_radio;
use crate::{CeroValido, Croquis, Estado, Forma, MAX_ENTIDADES, MAX_PUNTOS, MAX_RESTRICCIONES};
use motor::q64::{Ancho, Punto2, Q64};

/// Incógnitas por grupo.
pub const MAX_VARIABLES: usize = 1024;
/// Ecuaciones por grupo.
pub const MAX_ECUACIONES: usize = 512;

const NODOS: usize = MAX_PUNTOS + MAX_ENTIDADES;
const FUENTES: usize = MAX_RESTRICCIONES + MAX_ENTIDADES;
/// Marca de fuente «ecuación del arco» (el resto es el número de entidad).
const ARCO: u32 = 0x8000_0000;
/// Sin nodo (raíz de una fuente sin incógnitas).
const NINGUNO: u32 = u32::MAX;
/// Incógnitas por fila del jacobiano (8 nodos × 2 coordenadas).
const POR_FILA: usize = 16;

/// Residuo máximo aceptado: 10⁻¹² mm (con Q32 era 10⁻⁶: el número no daba para menos).
const TOLERANCIA: i128 = Q64::de_fraccion(1, 1_000_000_000_000).0;
/// Paso de las diferencias centrales: solo para el control de las derivadas en las pruebas.
#[cfg(test)]
const H: Q64 = Q64::de_fraccion(1, 1000);
const ITERACIONES: usize = 100;
/// Los pasos de pulido, ya dentro de la tolerancia, mientras el residuo baje.
const PULIDO: usize = 3;
/// El amortiguamiento λ: el inicial (10⁻⁶) y sus pisos al crecer (10⁻⁹) y al bajar (10⁻¹⁵).
const LAMBDA_INICIAL: Q64 = Q64::de_fraccion(1, 1_000_000);
const LAMBDA_PISO_SUBE: Q64 = Q64::de_fraccion(1, 1_000_000_000);
const LAMBDA_PISO_BAJA: Q64 = Q64::de_fraccion(1, 1_000_000_000_000_000);

/// El uno (crudo).
const UNO: i128 = Q64::UNO.0;

/// Una suma de productos de dos Q64 (Q128) a Q64: un redondeo; `None` si no entra.
fn a_q64(v: Ancho) -> Option<i128> {
    let r = v.a_i128(64);
    (r != i128::MAX && r != i128::MIN).then_some(r)
}

/// Una suma de productos (Q128) dividida por un Q64 (da Q64), redondeada; `None` si el divisor
/// es cero o no entra.
fn sobre(n: Ancho, d: i128) -> Option<i128> {
    let r = n.dividir(d)?;
    (r != i128::MAX && r != i128::MIN).then_some(r)
}

/// Producto de dos Q64 (un redondeo); `None` si no entra.
fn mul(a: i128, b: i128) -> Option<i128> {
    a_q64(Ancho::mul(a, b))
}

/// Cociente de dos Q64, redondeado; `None` si no entra o el divisor es cero.
fn div(a: i128, b: i128) -> Option<i128> {
    sobre(Ancho::mul(a, UNO), b)
}

/// Raíz cuadrada de un Q64 positivo (0 si no).
fn raiz(x: i128) -> i128 {
    if x <= 0 { 0 } else { Q64(x).raiz().0 }
}

/// Un crudo Q64 en mm (solo para las trazas de las pruebas).
#[cfg(test)]
fn f(v: i128) -> f64 {
    v as f64 / 18_446_744_073_709_551_616.0
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Resultado {
    /// Todas las restricciones se cumplen.
    Resuelto,
    /// Las restricciones no se pueden cumplir a la vez: los grupos en conflicto
    /// quedan como estaban.
    Conflicto,
    /// Un grupo supera [`MAX_VARIABLES`] o [`MAX_ECUACIONES`]: no se resolvió.
    Grande,
}

pub struct Resolutor {
    // ── Grupos ──
    padre: [u16; NODOS],
    raiz_fuente: [u32; FUENTES],
    fuentes: [u32; FUENTES],
    n_fuentes: usize,
    orden: [u32; FUENTES],
    cuenta: [u32; NODOS],
    // ── Incógnitas del grupo actual ──
    /// Nodo → incógnita + 1 (0 = no es incógnita del grupo).
    nodo_var: [u16; NODOS],
    var_nodo: [u32; MAX_VARIABLES],
    var_eje: [u8; MAX_VARIABLES],
    n_vars: usize,
    original: [Q64; MAX_VARIABLES],
    /// Para el análisis: la incógnita quedó definida.
    var_definida: [bool; MAX_VARIABLES],
    // ── Ecuaciones del grupo actual ──
    ec_fuente: [u32; MAX_ECUACIONES],
    ec_sub: [u8; MAX_ECUACIONES],
    n_ec: usize,
    /// Los residuos y la solución de cada paso (Q64).
    f: [i128; MAX_ECUACIONES],
    y: [i128; MAX_ECUACIONES],
    fila_col: [[u16; POR_FILA]; MAX_ECUACIONES],
    /// El jacobiano por filas (Q64).
    fila_val: [[i128; POR_FILA]; MAX_ECUACIONES],
    fila_n: [u8; MAX_ECUACIONES],
    /// El paso mientras se acumula (Q128, exacto: J por y).
    paso: [Ancho; MAX_VARIABLES],
    /// En el análisis, la fila pivote de cada columna.
    delta: [i128; MAX_VARIABLES],
    denso: [i128; MAX_VARIABLES],
    /// JJᵀ (m×m) para resolver, o J denso (m×n) para el rango (Q64).
    a: [i128; MAX_ECUACIONES * MAX_VARIABLES],
    /// El punto que se está arrastrando (se trata como anclado).
    arrastrado: u32,
    /// De qué se sostiene el número de cada cota antes de resolver: al terminar, el número
    /// acompaña a lo que mide (no queda suelto donde estaba).
    anclas: [(Punto2, Q64); MAX_RESTRICCIONES],
}

// SAFETY: enteros, bool, Q64 (i128) y Ancho (dos enteros): el cero es válido para todos.
unsafe impl CeroValido for Resolutor {}

// ── Fuentes de ecuaciones (restricciones y arcos) ────────────────────────

fn n_ec_fuente(c: &Croquis, s: u32) -> usize {
    if s & ARCO != 0 { 1 } else { c.restricciones[s as usize].tipo.n_ecuaciones() }
}

fn nodos_fuente(c: &Croquis, s: u32, out: &mut [u32; 8]) -> usize {
    if s & ARCO != 0 {
        if let Forma::Arco { c: cc, a, b } = c.forma((s & !ARCO) as u16) {
            out[0] = cc as u32;
            out[1] = a as u32;
            out[2] = b as u32;
            return 3;
        }
        return 0;
    }
    c.restricciones[s as usize].tipo.nodos(c, out)
}

fn residuos_fuente(c: &Croquis, s: u32, out: &mut [Q64; 2]) {
    if s & ARCO != 0 {
        out[1] = Q64::CERO;
        out[0] = match c.forma((s & !ARCO) as u16) {
            Forma::Arco { c: cc, a, b } => c.p(b).distancia(&c.p(cc)) - c.p(a).distancia(&c.p(cc)),
            _ => Q64::CERO,
        };
        return;
    }
    c.restricciones[s as usize].tipo.residuos(c, out);
}

// ── Valores de los nodos ─────────────────────────────────────────────────

fn leer_var(c: &Croquis, nodo: u32, eje: u8) -> Q64 {
    if (nodo as usize) < MAX_PUNTOS {
        let p = c.puntos[nodo as usize].p;
        if eje == 0 { p.x } else { p.y }
    } else {
        match c.entidades[nodo as usize - MAX_PUNTOS].forma {
            Forma::Circulo { r, .. } => r,
            _ => Q64::CERO,
        }
    }
}

fn poner_var(c: &mut Croquis, nodo: u32, eje: u8, v: Q64) {
    if (nodo as usize) < MAX_PUNTOS {
        let p = &mut c.puntos[nodo as usize].p;
        if eje == 0 { p.x = v } else { p.y = v }
    } else if let Forma::Circulo { r, .. } = &mut c.entidades[nodo as usize - MAX_PUNTOS].forma {
        *r = v;
    }
}

impl Resolutor {
    fn fijo(&self, c: &Croquis, nodo: u32) -> bool {
        (nodo as usize) < MAX_PUNTOS && (c.puntos[nodo as usize].fijo || nodo == self.arrastrado)
    }

    fn raiz(&mut self, mut x: u32) -> u32 {
        while self.padre[x as usize] as u32 != x {
            let abuelo = self.padre[self.padre[x as usize] as usize];
            self.padre[x as usize] = abuelo;
            x = abuelo as u32;
        }
        x
    }

    fn unir(&mut self, a: u32, b: u32) {
        let (ra, rb) = (self.raiz(a), self.raiz(b));
        if ra != rb {
            self.padre[ra.max(rb) as usize] = ra.min(rb) as u16;
        }
    }

    /// Junta las fuentes de ecuaciones y las ordena por grupo.
    fn armar_grupos(&mut self, c: &Croquis) {
        for i in 0..NODOS {
            self.padre[i] = i as u16;
        }
        self.n_fuentes = 0;
        for r in c.vivas_restricciones() {
            if c.restricciones[r as usize].tipo.n_ecuaciones() > 0 {
                self.fuentes[self.n_fuentes] = r as u32;
                self.n_fuentes += 1;
            }
        }
        for e in c.vivos_entidades() {
            if matches!(c.forma(e), Forma::Arco { .. }) {
                self.fuentes[self.n_fuentes] = ARCO | e as u32;
                self.n_fuentes += 1;
            }
        }
        // Unir los nodos libres de cada fuente (un punto anclado no une grupos).
        let mut nodos = [0u32; 8];
        for i in 0..self.n_fuentes {
            let n = nodos_fuente(c, self.fuentes[i], &mut nodos);
            let mut primero = NINGUNO;
            for &x in &nodos[..n] {
                if self.fijo(c, x) {
                    continue;
                }
                if primero == NINGUNO {
                    primero = x;
                } else {
                    self.unir(primero, x);
                }
            }
        }
        // Raíz de cada fuente y orden por raíz (cuenta y reparto).
        self.cuenta.fill(0);
        let mut sin_libres = 0usize;
        for i in 0..self.n_fuentes {
            let n = nodos_fuente(c, self.fuentes[i], &mut nodos);
            let libre = nodos[..n].iter().copied().find(|&x| !self.fijo(c, x));
            let r = match libre {
                Some(x) => self.raiz(x),
                None => NINGUNO,
            };
            self.raiz_fuente[i] = r;
            if r == NINGUNO {
                sin_libres += 1;
            } else {
                self.cuenta[r as usize] += 1;
            }
        }
        // Las fuentes sin incógnitas van primero; después, por raíz.
        let mut pos = sin_libres as u32;
        for k in 0..NODOS {
            let n = self.cuenta[k];
            self.cuenta[k] = pos;
            pos += n;
        }
        let mut pos_sin = 0usize;
        for i in 0..self.n_fuentes {
            let r = self.raiz_fuente[i];
            if r == NINGUNO {
                self.orden[pos_sin] = i as u32;
                pos_sin += 1;
            } else {
                self.orden[self.cuenta[r as usize] as usize] = i as u32;
                self.cuenta[r as usize] += 1;
            }
        }
    }

    /// Resuelve todo el croquis y analiza qué quedó definido.
    pub fn resolver(&mut self, c: &mut Croquis) -> Resultado {
        self.arrastrado = NINGUNO;
        self.tomar_anclas(c);
        let r = self.resolver_con(c, true);
        self.acompanar_cotas(c);
        r
    }

    /// Anota de qué se sostiene el número de cada cota.
    fn tomar_anclas(&mut self, c: &Croquis) {
        for r in c.vivas_restricciones() {
            if let Some(a) = c.ancla_cota(r) {
                self.anclas[r as usize] = a;
            }
        }
    }

    /// Cada número de cota se corre con lo que mide.
    fn acompanar_cotas(&self, c: &mut Croquis) {
        for r in 0..c.n_restricciones as u16 {
            if c.restricciones[r as usize].tipo.es_cota() {
                c.acompanar_cota(r, self.anclas[r as usize]);
            }
        }
    }

    /// Lleva el punto `p` a `destino` y acomoda el resto (sin análisis, para
    /// arrastrar con el ratón). Si `p` no puede ir justo ahí (p. ej. está
    /// sobre un círculo de radio fijo), queda en el lugar posible más cercano;
    /// si no se mueve en absoluto (está definido o anclado), vuelve a su lugar
    /// y da `Conflicto`.
    pub fn arrastrar(&mut self, c: &mut Croquis, p: u16, destino: Punto2) -> Resultado {
        let antes = c.puntos[p as usize].p;
        if c.puntos[p as usize].fijo || !c.puntos[p as usize].vivo {
            return Resultado::Conflicto;
        }
        self.tomar_anclas(c);
        let r = self.arrastrar_sin_cotas(c, p, destino, antes);
        self.acompanar_cotas(c);
        r
    }

    fn arrastrar_sin_cotas(&mut self, c: &mut Croquis, p: u16, destino: Punto2, antes: Punto2) -> Resultado {
        // 1) El punto exactamente en el ratón; el resto se acomoda.
        c.puntos[p as usize].p = destino;
        self.arrastrado = p as u32;
        let r = self.resolver_con(c, false);
        self.arrastrado = NINGUNO;
        if r == Resultado::Resuelto {
            return r;
        }
        // 2) Desde el ratón, todo libre: la corrección de mínima norma lo deja
        //    cerca de donde se quiso llevar.
        c.puntos[p as usize].p = destino;
        let r = self.resolver_con(c, false);
        if r == Resultado::Resuelto && c.puntos[p as usize].p.distancia(&antes) > Q64::de_fraccion(1, 1000) {
            return r;
        }
        c.puntos[p as usize].p = antes;
        self.resolver_con(c, false);
        Resultado::Conflicto
    }

    fn resolver_con(&mut self, c: &mut Croquis, analizar: bool) -> Resultado {
        self.armar_grupos(c);
        let mut resultado = Resultado::Resuelto;
        let mut libres_total = 0u32;
        if analizar {
            for i in 0..c.n_puntos {
                c.puntos[i].definido = c.puntos[i].vivo && c.puntos[i].fijo;
            }
            for e in 0..c.n_entidades {
                c.entidades[e].radio_definido = false;
            }
        }
        // nodo_var también dice, al final, qué nodos fueron incógnita de algún
        // grupo (los grupos no comparten nodos libres).
        self.nodo_var.fill(0);

        // Fuentes sin incógnitas: solo se comprueban.
        let mut i = 0;
        while i < self.n_fuentes && self.raiz_fuente[self.orden[i] as usize] == NINGUNO {
            let s = self.fuentes[self.orden[i] as usize];
            let mut out = [Q64::CERO; 2];
            residuos_fuente(c, s, &mut out);
            if out[..n_ec_fuente(c, s)].iter().any(|r| r.0.unsigned_abs() > 10 * TOLERANCIA as u128) {
                resultado = Resultado::Conflicto;
            }
            i += 1;
        }
        // Grupos.
        while i < self.n_fuentes {
            let raiz = self.raiz_fuente[self.orden[i] as usize];
            let mut j = i;
            while j < self.n_fuentes && self.raiz_fuente[self.orden[j] as usize] == raiz {
                j += 1;
            }
            match self.resolver_grupo(c, i, j, analizar) {
                Ok(libres) => libres_total += libres,
                Err(r) => {
                    if resultado == Resultado::Resuelto || r == Resultado::Grande {
                        resultado = r;
                    }
                }
            }
            i = j;
        }
        if analizar {
            // Grados de libertad de lo que no está en ningún grupo.
            for p in 0..c.n_puntos {
                let pt = c.puntos[p];
                if pt.vivo && !pt.fijo && self.nodo_var[p] == 0 {
                    libres_total += 2;
                }
            }
            for e in c.vivos_entidades() {
                if matches!(c.forma(e), Forma::Circulo { .. }) && self.nodo_var[nodo_radio(e) as usize] == 0 {
                    libres_total += 1;
                }
            }
            c.grados_libres = libres_total;
            c.estado = match resultado {
                Resultado::Resuelto if libres_total == 0 => Estado::Definido,
                Resultado::Resuelto => Estado::Subdefinido,
                _ => Estado::Conflicto,
            };
        }
        resultado
    }

    /// Resuelve las fuentes `orden[i..j]` (un grupo). Devuelve los grados de
    /// libertad que le quedan (con `analizar`) o el problema.
    fn resolver_grupo(&mut self, c: &mut Croquis, i: usize, j: usize, analizar: bool) -> Result<u32, Resultado> {
        self.preparar_grupo(c, i, j)?;
        let convergio = self.iterar(c);
        if !convergio {
            for v in 0..self.n_vars {
                poner_var(c, self.var_nodo[v], self.var_eje[v], self.original[v]);
            }
            return Err(Resultado::Conflicto);
        }
        // Radios de círculo nunca negativos.
        for v in 0..self.n_vars {
            if self.var_eje[v] == 2 {
                let r = leer_var(c, self.var_nodo[v], 2);
                poner_var(c, self.var_nodo[v], 2, r.abs());
            }
        }
        if !analizar {
            return Ok(0);
        }
        let libres = self.analizar(c);
        Ok(libres)
    }

    /// Las incógnitas y las ecuaciones del grupo `orden[i..j]`.
    fn preparar_grupo(&mut self, c: &Croquis, i: usize, j: usize) -> Result<(), Resultado> {
        // Incógnitas y ecuaciones.
        self.n_vars = 0;
        self.n_ec = 0;
        let mut nodos = [0u32; 8];
        let mut grande = false;
        for k in i..j {
            let s = self.fuentes[self.orden[k] as usize];
            let n = nodos_fuente(c, s, &mut nodos);
            for &x in &nodos[..n] {
                if self.fijo(c, x) || self.nodo_var[x as usize] != 0 {
                    continue;
                }
                let ejes = if (x as usize) < MAX_PUNTOS { 2 } else { 1 };
                if self.n_vars + ejes > MAX_VARIABLES {
                    grande = true;
                    break;
                }
                self.nodo_var[x as usize] = self.n_vars as u16 + 1;
                for e in 0..ejes {
                    self.var_nodo[self.n_vars] = x;
                    self.var_eje[self.n_vars] = if ejes == 1 { 2 } else { e as u8 };
                    self.original[self.n_vars] = leer_var(c, x, self.var_eje[self.n_vars]);
                    self.n_vars += 1;
                }
            }
            for sub in 0..n_ec_fuente(c, s) {
                if self.n_ec >= MAX_ECUACIONES {
                    grande = true;
                    break;
                }
                self.ec_fuente[self.n_ec] = s;
                self.ec_sub[self.n_ec] = sub as u8;
                self.n_ec += 1;
            }
        }
        if grande {
            return Err(Resultado::Grande);
        }
        Ok(())
    }

    /// Residuos del grupo en `f`; devuelve la suma de cuadrados (Q128, exacta) y el máximo.
    fn evaluar(&mut self, c: &Croquis) -> (Ancho, i128) {
        let (mut suma, mut max) = (Ancho::CERO, 0i128);
        let mut k = 0;
        while k < self.n_ec {
            let s = self.ec_fuente[k];
            let mut out = [Q64::CERO; 2];
            residuos_fuente(c, s, &mut out);
            let n = n_ec_fuente(c, s);
            for sub in 0..n {
                let v = out[sub].0;
                self.f[k + sub] = v;
                suma = suma + Ancho::mul(v, v);
                max = max.max(v.saturating_abs());
            }
            k += n;
        }
        (suma, max)
    }

    /// **El jacobiano analítico**, fila por fila: las derivadas exactas de cada fuente,
    /// solo las de sus incógnitas (Q64).
    fn jacobiano(&mut self, c: &mut Croquis) {
        let mut k = 0;
        while k < self.n_ec {
            let s = self.ec_fuente[k];
            let n_ec = n_ec_fuente(c, s);
            let d: Derivadas = if s & ARCO != 0 { de_arco(c, (s & !ARCO) as u16) } else { c.restricciones[s as usize].tipo.derivadas(c) };
            for sub in 0..n_ec {
                let fila = k + sub;
                self.fila_n[fila] = 0;
                for t in 0..d.n[sub] as usize {
                    let (x, eje) = (d.nodo[sub][t], d.eje[sub][t]);
                    let base = self.nodo_var[x as usize];
                    if base == 0 || self.fijo(c, x) {
                        continue;
                    }
                    let v = base as usize - 1 + if eje == EJE_RADIO { 0 } else { eje as usize };
                    let m = self.fila_n[fila] as usize;
                    if let Some(j) = (0..m).find(|&j| self.fila_col[fila][j] as usize == v) {
                        self.fila_val[fila][j] = self.fila_val[fila][j].saturating_add(d.valor[sub][t].0);
                    } else if m < POR_FILA {
                        self.fila_col[fila][m] = v as u16;
                        self.fila_val[fila][m] = d.valor[sub][t].0;
                        self.fila_n[fila] += 1;
                    }
                }
            }
            k += n_ec;
        }
    }

    /// El jacobiano por diferencias centrales (el de antes): el control de las derivadas en
    /// las pruebas.
    #[cfg(test)]
    fn jacobiano_numerico(&mut self, c: &mut Croquis) {
        let mut nodos = [0u32; 8];
        let dos_h = 2 * H.0;
        let mut k = 0;
        while k < self.n_ec {
            let s = self.ec_fuente[k];
            let n_ec = n_ec_fuente(c, s);
            let n = nodos_fuente(c, s, &mut nodos);
            for sub in 0..n_ec {
                self.fila_n[k + sub] = 0;
            }
            for &x in &nodos[..n] {
                let base = self.nodo_var[x as usize];
                if base == 0 || self.fijo(c, x) {
                    continue;
                }
                let ejes = if (x as usize) < MAX_PUNTOS { 2 } else { 1 };
                for e in 0..ejes {
                    let v = base as usize - 1 + e;
                    let eje = self.var_eje[v];
                    let val = leer_var(c, x, eje);
                    let (mut mas, mut menos) = ([Q64::CERO; 2], [Q64::CERO; 2]);
                    poner_var(c, x, eje, val + H);
                    residuos_fuente(c, s, &mut mas);
                    poner_var(c, x, eje, val - H);
                    residuos_fuente(c, s, &mut menos);
                    poner_var(c, x, eje, val);
                    for sub in 0..n_ec {
                        let fila = k + sub;
                        let m = self.fila_n[fila] as usize;
                        if m < POR_FILA {
                            self.fila_col[fila][m] = v as u16;
                            self.fila_val[fila][m] = div(mas[sub].0 - menos[sub].0, dos_h).unwrap_or(0);
                            self.fila_n[fila] += 1;
                        }
                    }
                }
            }
            k += n_ec;
        }
    }

    /// Levenberg–Marquardt de mínima norma. `true` si se cumplió todo.
    fn iterar(&mut self, c: &mut Croquis) -> bool {
        let (mut suma, mut max) = self.evaluar(c);
        if max == 0 {
            return true;
        }
        // Ya dentro de la tolerancia, unos pasos de **pulido** mientras el residuo baje: lo que se
        // puede cumplir al bit queda al bit (una horizontal, dos Y iguales).
        let mut pulido = 0;
        let mut lambda = LAMBDA_INICIAL;
        let subir = |l: Q64, k: i128| Q64(l.0.saturating_mul(k)).max(LAMBDA_PISO_SUBE);
        let m = self.n_ec;
        for _ in 0..ITERACIONES {
            self.jacobiano(c);
            if self.armar_jjt().is_none() {
                return false;
            }
            // Probar pasos con λ creciente hasta que la suma baje.
            let mut mejoro = false;
            for _ in 0..12 {
                if !self.resolver_amortiguado(lambda) {
                    #[cfg(test)]
                    if std::env::var("TRAZA").is_ok() {
                        std::eprintln!("λ {:.3e}: no definida positiva o no entra", f(lambda.0));
                    }
                    lambda = subir(lambda, 10);
                    continue;
                }
                // δ = −Jᵀ y, exacto en 256 bits; a Q64 con un redondeo al mover.
                self.paso[..self.n_vars].fill(Ancho::CERO);
                for fila in 0..m {
                    for t in 0..self.fila_n[fila] as usize {
                        let col = self.fila_col[fila][t] as usize;
                        self.paso[col] = self.paso[col] - Ancho::mul(self.fila_val[fila][t], self.y[fila]);
                    }
                }
                // Probar el paso.
                let mut entra = true;
                for v in 0..self.n_vars {
                    let (x, e) = (self.var_nodo[v], self.var_eje[v]);
                    let actual = leer_var(c, x, e).0;
                    self.denso[v] = actual;
                    match a_q64(self.paso[v]).and_then(|p| actual.checked_add(p)) {
                        Some(nuevo) => poner_var(c, x, e, Q64(nuevo)),
                        None => entra = false,
                    }
                }
                let (nueva, nuevo_max) = if entra { self.evaluar(c) } else { (suma, max) };
                #[cfg(test)]
                if std::env::var("TRAZA").is_ok() {
                    std::eprintln!("λ {:.3e} máx {:.3e} → {:.3e}", f(lambda.0), f(max), f(nuevo_max));
                }
                if entra && nueva < suma {
                    suma = nueva;
                    max = nuevo_max;
                    lambda = lambda.div_entero(4).max(LAMBDA_PISO_BAJA);
                    mejoro = true;
                    break;
                }
                // Deshacer y amortiguar más.
                for v in 0..self.n_vars {
                    poner_var(c, self.var_nodo[v], self.var_eje[v], Q64(self.denso[v]));
                }
                self.evaluar(c);
                lambda = subir(lambda, 8);
            }
            if max <= TOLERANCIA {
                if max == 0 || pulido >= PULIDO {
                    return true;
                }
                pulido += 1;
            }
            if !mejoro {
                return max <= TOLERANCIA;
            }
        }
        max <= TOLERANCIA
    }

    /// `a` ← JJᵀ (m×m, fila mayor; cada término exacto en 256 bits y un redondeo).
    fn armar_jjt(&mut self) -> Option<()> {
        let m = self.n_ec;
        self.denso[..self.n_vars].fill(0);
        for i in 0..m {
            for t in 0..self.fila_n[i] as usize {
                self.denso[self.fila_col[i][t] as usize] = self.fila_val[i][t];
            }
            for jf in i..m {
                let mut s = Ancho::CERO;
                for t in 0..self.fila_n[jf] as usize {
                    s = s + Ancho::mul(self.denso[self.fila_col[jf][t] as usize], self.fila_val[jf][t]);
                }
                let v = a_q64(s)?;
                self.a[i * m + jf] = v;
                self.a[jf * m + i] = v;
            }
            for t in 0..self.fila_n[i] as usize {
                self.denso[self.fila_col[i][t] as usize] = 0;
            }
        }
        Some(())
    }

    /// Resuelve (JJᵀ + λ·(1 + diag)) y = f por Cholesky. La factorización va
    /// en la mitad inferior de `a` (con la diagonal); la superior no se toca,
    /// así que con otro λ se rearma desde ella y la diagonal se recalcula de
    /// las filas del jacobiano. `false` si no es definida positiva o no entra.
    fn resolver_amortiguado(&mut self, lambda: Q64) -> bool {
        self.cholesky(lambda).is_some()
    }

    fn cholesky(&mut self, lambda: Q64) -> Option<()> {
        let m = self.n_ec;
        if m == 0 {
            return Some(());
        }
        for i in 0..m {
            // Restaurar fila i de la mitad inferior desde la superior.
            for k in 0..i {
                self.a[i * m + k] = self.a[k * m + i];
            }
            let mut d = Ancho::CERO;
            for t in 0..self.fila_n[i] as usize {
                d = d + Ancho::mul(self.fila_val[i][t], self.fila_val[i][t]);
            }
            let d = a_q64(d)?;
            self.a[i * m + i] = d.checked_add(mul(lambda.0, UNO.checked_add(d)?)?)?;
        }
        for j in 0..m {
            // s = a_jj − Σ L_jk² (exacto en 256 bits, un redondeo).
            let mut s = Ancho::mul(self.a[j * m + j], UNO);
            for k in 0..j {
                let l = self.a[j * m + k];
                s = s - Ancho::mul(l, l);
            }
            let s = a_q64(s)?;
            if s <= 0 {
                return None;
            }
            let d = raiz(s);
            if d == 0 {
                return None;
            }
            self.a[j * m + j] = d;
            for i in j + 1..m {
                let mut s = Ancho::mul(self.a[i * m + j], UNO);
                for k in 0..j {
                    s = s - Ancho::mul(self.a[i * m + k], self.a[j * m + k]);
                }
                self.a[i * m + j] = sobre(s, d)?;
            }
        }
        // L z = f ; Lᵀ y = z: cada suma exacta en 256 bits y un redondeo por incógnita.
        for i in 0..m {
            let mut s = Ancho::mul(self.f[i], UNO);
            for k in 0..i {
                s = s - Ancho::mul(self.a[i * m + k], self.y[k]);
            }
            self.y[i] = sobre(s, self.a[i * m + i])?;
        }
        for i in (0..m).rev() {
            let mut s = Ancho::mul(self.y[i], UNO);
            for k in i + 1..m {
                s = s - Ancho::mul(self.a[k * m + i], self.y[k]);
            }
            self.y[i] = sobre(s, self.a[i * m + i])?;
        }
        Some(())
    }

    /// Rango del jacobiano (RREF con pivote parcial sobre J denso, en Q64): marca los
    /// puntos y radios definidos y devuelve los grados de libertad del grupo.
    fn analizar(&mut self, c: &mut Croquis) -> u32 {
        let (m, n) = (self.n_ec, self.n_vars);
        self.jacobiano(c);
        self.a[..m * n].fill(0);
        let mut escala = UNO;
        for i in 0..m {
            for t in 0..self.fila_n[i] as usize {
                let v = self.fila_val[i][t];
                self.a[i * n + self.fila_col[i][t] as usize] = v;
                escala = escala.max(v.saturating_abs());
            }
        }
        // Las tolerancias: 10⁻⁵ de la escala para el pivote, 10⁻⁴ para el peso en el núcleo.
        let tol = Q64(escala).mul(Q64::de_fraccion(1, 100_000)).0;
        let peso = Q64::de_fraccion(1, 10_000).0;
        // Fila pivote de cada columna, en `delta` (−1 = columna libre).
        let mut fila = 0usize;
        for col in 0..n {
            self.delta[col] = -1;
            if fila >= m {
                continue;
            }
            let mut mejor = fila;
            for r in fila + 1..m {
                if self.a[r * n + col].unsigned_abs() > self.a[mejor * n + col].unsigned_abs() {
                    mejor = r;
                }
            }
            if self.a[mejor * n + col].saturating_abs() <= tol {
                continue;
            }
            if mejor != fila {
                for k in 0..n {
                    self.a.swap(mejor * n + k, fila * n + k);
                }
            }
            let piv = self.a[fila * n + col];
            for k in col..n {
                let v = self.a[fila * n + k];
                self.a[fila * n + k] = div(v, piv).unwrap_or(if (v < 0) != (piv < 0) { i128::MIN } else { i128::MAX });
            }
            for r in 0..m {
                if r == fila {
                    continue;
                }
                let factor = self.a[r * n + col];
                if factor != 0 {
                    for k in col..n {
                        let resta = mul(factor, self.a[fila * n + k]).unwrap_or(0);
                        self.a[r * n + k] = self.a[r * n + k].saturating_sub(resta);
                    }
                }
            }
            self.delta[col] = fila as i128;
            fila += 1;
        }
        let rango = fila;
        // Una incógnita está definida si es columna pivote y su fila no tiene
        // peso en ninguna columna libre (no se mueve en el núcleo).
        for v in 0..n {
            self.var_definida[v] = false;
            if self.delta[v] < 0 {
                continue;
            }
            let f = self.delta[v] as usize;
            self.var_definida[v] = (0..n).all(|col| self.delta[col] >= 0 || self.a[f * n + col].saturating_abs() <= peso);
        }
        for v in 0..n {
            let nodo = self.var_nodo[v];
            if (nodo as usize) < MAX_PUNTOS {
                // El punto, si sus dos coordenadas quedaron definidas.
                if self.var_eje[v] == 0 {
                    c.puntos[nodo as usize].definido = self.var_definida[v] && self.var_definida[v + 1];
                }
            } else {
                c.entidades[nodo as usize - MAX_PUNTOS].radio_definido = self.var_definida[v];
            }
        }
        (n - rango) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::{croquis, nuevo, pt, q};
    use crate::Tipo;

    fn cerca(a: Q64, b: Q64) -> bool {
        (a - b).abs() < Q64::de_fraccion(1, 10_000)
    }

    /// Rectángulo (casi) de 4 líneas: devuelve los puntos y las líneas.
    fn rectangulo(c: &mut Croquis) -> ([u16; 4], [u16; 4]) {
        let p = [
            c.agregar_punto(pt(0, 0)).unwrap(),
            c.agregar_punto(Punto2::new(q(48), Q64::de_fraccion(3, 2))).unwrap(),
            c.agregar_punto(Punto2::new(q(51), q(29))).unwrap(),
            c.agregar_punto(Punto2::new(Q64::de_fraccion(-1, 2), q(31))).unwrap(),
        ];
        let l = [
            c.agregar_linea(p[0], p[1], 0).unwrap(),
            c.agregar_linea(p[1], p[2], 0).unwrap(),
            c.agregar_linea(p[2], p[3], 0).unwrap(),
            c.agregar_linea(p[3], p[0], 0).unwrap(),
        ];
        c.agregar_restriccion(Tipo::Horizontal { a: p[0], b: p[1] }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Horizontal { a: p[3], b: p[2] }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Vertical { a: p[1], b: p[2] }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Vertical { a: p[0], b: p[3] }, Punto2::ORIGEN);
        (p, l)
    }

    #[test]
    fn una_relacion_repetida_no_cuenta_dos_veces() {
        // El caso 37 del diferencial: la misma perpendicular dos veces y una distancia; g anclado.
        // Incógnitas: h, e, f (6); ecuaciones independientes: 2 → 4 grados de libertad.
        let w = "CW 1\nBLOQUE 400 400 18\nMAYA 0 9\nCARA arriba\nCAPA grabado\nPROF 1\nP e 119.042 63.567\nP f 161.054 163.563\nP g 132.143 139.414\nP h 120.061 224.899\nR e f\nR g h\nPERP g h e f\nFIJO g\nD g h 94\nPERP e f g h\n";
        let c = croquis();
        crate::codigo_w::leer(w, c).unwrap();
        let r = nuevo::<Resolutor>();
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!(c.grados_libres, 4);
    }

    #[test]
    fn la_relacion_repetida_no_esta_en_el_borde() {
        // La misma geometría corrida de a 0,0007 mm, 20 veces: siempre 4 grados de libertad (con
        // el paso de 10⁻³ en el jacobiano, 6 de las 20 daban 3).
        extern crate std;
        for k in 0..20 {
            // En diezmilésimas de mm: 7 por paso.
            let mm = |v: i64| std::format!("{}.{:04}", v / 10_000, v % 10_000);
            let w = std::format!("CW 1\nBLOQUE 400 400 18\nMAYA 0 9\nCARA arriba\nCAPA grabado\nPROF 1\nP e {} 63.567\nP f 161.054 {}\nP g 132.143 139.414\nP h {} 224.899\nR e f\nR g h\nPERP g h e f\nFIJO g\nD g h 94\nPERP e f g h\n", mm(1_190_420 + 7 * k), mm(1_635_630 - 7 * k), mm(1_200_610 + 7 * k));
            let c = croquis();
            crate::codigo_w::leer(&w, c).unwrap();
            let r = nuevo::<Resolutor>();
            assert_eq!(r.resolver(c), Resultado::Resuelto);
            assert_eq!(c.grados_libres, 4, "corrimiento {k}");
        }
    }

    /// Compara, grupo por grupo, el jacobiano exacto con el numérico; devuelve cuántas
    /// derivadas comparó y la mayor diferencia (relativa a max(1, |valor|)).
    fn comparar_jacobianos(c: &mut Croquis) -> (usize, f64) {
        extern crate std;
        let r = nuevo::<Resolutor>();
        r.arrastrado = NINGUNO;
        r.armar_grupos(c);
        r.nodo_var.fill(0);
        let (mut cuantas, mut peor) = (0usize, 0f64);
        let mut i = 0;
        while i < r.n_fuentes && r.raiz_fuente[r.orden[i] as usize] == NINGUNO {
            i += 1;
        }
        while i < r.n_fuentes {
            let raiz = r.raiz_fuente[r.orden[i] as usize];
            let mut j = i;
            while j < r.n_fuentes && r.raiz_fuente[r.orden[j] as usize] == raiz {
                j += 1;
            }
            r.preparar_grupo(c, i, j).unwrap();
            let m = r.n_ec;
            let denso = |r: &Resolutor| -> std::vec::Vec<std::vec::Vec<f64>> {
                (0..m).map(|f| {
                    let mut v = std::vec![0f64; r.n_vars];
                    for t in 0..r.fila_n[f] as usize {
                        v[r.fila_col[f][t] as usize] += r.fila_val[f][t] as f64 / 18_446_744_073_709_551_616.0;
                    }
                    v
                }).collect()
            };
            r.jacobiano(c);
            let exacto = denso(r);
            r.jacobiano_numerico(c);
            let numerico = denso(r);
            for (fa, fb) in exacto.iter().zip(&numerico) {
                for (a, b) in fa.iter().zip(fb) {
                    cuantas += 1;
                    peor = peor.max((a - b).abs() / a.abs().max(1.0));
                }
            }
            i = j;
        }
        if std::env::var("MOSTRAR").is_ok() {
            std::eprintln!("comparadas {cuantas}, peor {peor:.2e}");
        }
        (cuantas, peor)
    }

    #[test]
    fn las_derivadas_exactas_coinciden_con_las_numericas() {
        // Las relaciones del código W: el frente de cajón y lo oblicuo, desacomodados (antes de
        // resolver) y resueltos.
        let frente = include_str!("../examples/programas/frente_de_cajon.cw");
        let oblicuo = "CW 1\nBLOQUE 200 100 20\nMAYA 0 9\nCARA arriba\nP a 0 0\nP b 30 40\nP c 10 0\nP d 30 26\nP e 50 0\nP f 58 6\nP m 15 20\nP x 5 30\nP y 40 7\nR a b\nR c d\nR e f\nPARALELO a b c d\nD c d 33\nANGULO a b e f -23.5\nPERP c d e f\nD e f 10\nMEDIO m a b\nSIMETRICO x y c d\nFIJO a\n";
        for texto in [frente, oblicuo] {
            let c = croquis();
            crate::codigo_w::leer(texto, c).unwrap();
            // Desacomodar: corrido 1,3 mm cada punto libre.
            for i in 0..c.n_puntos {
                if !c.puntos[i].fijo {
                    c.puntos[i].p = c.puntos[i].p + Punto2::new(Q64::de_fraccion(13 * (i as i64 % 3 - 1), 10), Q64::de_fraccion(13 * (i as i64 % 2), 10));
                }
            }
            let (n, peor) = comparar_jacobianos(c);
            assert!(n > 40 && peor < 1e-4, "desacomodado: {n} derivadas, peor {peor}");
            nuevo::<Resolutor>().resolver(c);
            let (n, peor) = comparar_jacobianos(c);
            assert!(n > 40 && peor < 1e-4, "resuelto: {n} derivadas, peor {peor}");
        }
        // Las que se agregan a mano: concéntrico, sobre una recta, un círculo, un arco o un punto,
        // distancia a una recta, diámetro, iguales entre rectas, tangentes recta-arco con punta
        // común, arco-arco unidos y círculo-círculo por fuera y por dentro.
        let c = croquis();
        let p = |c: &mut Croquis, x: i64, y: i64| c.agregar_punto(Punto2::new(Q64::de_fraccion(x, 10), Q64::de_fraccion(y, 10))).unwrap();
        let (a, b, d, e) = (p(c, 0, 0), p(c, 400, 30), p(c, 50, 300), p(c, 420, 280));
        let l1 = c.agregar_linea(a, b, 0).unwrap();
        let l2 = c.agregar_linea(d, e, 0).unwrap();
        let (o1, o2, o3) = (p(c, 200, 150), p(c, 600, 150), p(c, 210, 160));
        let k1 = c.agregar_circulo(o1, Q64::de_entero(5), 0).unwrap();
        let k2 = c.agregar_circulo(o2, Q64::de_entero(15), 0).unwrap();
        let k3 = c.agregar_circulo(o3, Q64::de_entero(2), 0).unwrap();
        // Un arco que arranca en b (tangente a l1 en b) y otro unido a él.
        let (ca, fa) = (p(c, 410, 140), p(c, 520, 140));
        let ar = c.agregar_arco(ca, b, fa, 0).unwrap();
        let (cb, fb) = (p(c, 620, 130), p(c, 700, 200));
        let ar2 = c.agregar_arco(cb, fa, fb, 0).unwrap();
        let (q1, q2, q3, q4, q5) = (p(c, 100, 20), p(c, 230, 160), p(c, 450, 220), p(c, 10, 10), p(c, 300, 100));
        let suelto = c.agregar_punto_suelto(q4, 0).unwrap();
        for t in [
            Tipo::Concentrico { e1: k1, e2: k3 },
            Tipo::EnEntidad { p: q1, e: l1 },
            Tipo::EnEntidad { p: q2, e: k1 },
            Tipo::EnEntidad { p: q3, e: ar },
            Tipo::EnEntidad { p: q5, e: suelto },
            Tipo::DistanciaPuntoLinea { p: q5, e: l2, v: Q64::de_entero(20), signo: -1 },
            Tipo::Diametro { e: k2, v: Q64::de_entero(30) },
            Tipo::Igual { e1: l1, e2: l2 },
            Tipo::Tangente { e1: l1, e2: ar, signo: 1 },
            Tipo::Tangente { e1: ar, e2: ar2, signo: 1 },
            Tipo::Tangente { e1: k1, e2: k2, signo: 1 },
            Tipo::Tangente { e1: k2, e2: k3, signo: 2 },
            Tipo::Tangente { e1: l2, e2: k2, signo: -1 },
        ] {
            c.agregar_restriccion(t, Punto2::ORIGEN).unwrap();
        }
        let (n, peor) = comparar_jacobianos(c);
        assert!(n > 100 && peor < 1e-4, "a mano: {n} derivadas, peor {peor}");
    }

    #[test]
    fn una_recta_corta_paralela_a_una_larga() {
        // El caso 2665 del diferencial: a-b mide 1,66 mm y tiene que quedar paralela a e-f (247 mm);
        // y un punto medio. Nada anclado: se cumple fácil.
        let w = "CW 1\nBLOQUE 400 400 18\nMAYA 0 9\nCARA arriba\nCAPA grabado\nPROF 1\nP a 81.226 222.843\nP b 80.602 224.384\nP c 110.493 191.133\nP d 258.252 186.402\nP e 123.792 23.579\nP f 122.067 270.481\nP g 219.225 196.864\nP h 256.476 42.555\nP m 238.971 219.930\nR a b\nR c d\nR e f\nR g h\nMEDIO m g h\nPARALELO a b e f\n";
        let c = croquis();
        crate::codigo_w::leer(w, c).unwrap();
        assert_eq!(nuevo::<Resolutor>().resolver(c), Resultado::Resuelto);
    }

    /// La recta más corta del croquis (mm).
    fn recta_mas_corta(c: &Croquis) -> f64 {
        (0..c.n_entidades)
            .filter_map(|e| match c.entidades[e].forma {
                Forma::Linea { a, b } => Some(c.p(a).distancia(&c.p(b)).0 as f64 / 18_446_744_073_709_551_616.0),
                _ => None,
            })
            .fold(f64::MAX, f64::min)
    }

    #[test]
    fn las_relaciones_de_direccion_no_colapsan_rectas() {
        // El caso 826 del diferencial: a-b paralela a e-f y g-h perpendicular a e-f. Con la
        // segunda dirección sin normalizar, el resolutor lo «resolvía» achicando una recta a
        // 3,5·10⁻⁹ mm; con las dos normalizadas, se resuelve con las rectas enteras.
        let w = "CW 1\nBLOQUE 400 400 18\nMAYA 0 9\nCARA arriba\nCAPA grabado\nPROF 1\nP a 28.802 66.220\nP b 209.998 95.211\nP c 222.094 192.913\nP d 204.801 82.472\nP e 259.903 190.959\nP f 244.745 54.049\nP g 30.088 100.716\nP h 93.452 239.228\nR a b\nR c d\nR e f\nR g h\nPARALELO a b e f\nFIJO a\nPERP g h e f\n";
        let c = croquis();
        crate::codigo_w::leer(w, c).unwrap();
        assert_eq!(nuevo::<Resolutor>().resolver(c), Resultado::Resuelto);
        assert!(recta_mas_corta(c) > 100.0, "{}", recta_mas_corta(c));
        // Una contradicción (perpendicular y paralela entre las mismas rectas) es un conflicto, no
        // una recta colapsada; el croquis queda como estaba.
        let w = "CW 1\nBLOQUE 400 400 18\nMAYA 0 9\nCARA arriba\nCAPA grabado\nPROF 1\nP a 10 10\nP b 110 30\nP c 20 80\nP d 140 70\nR a b\nR c d\nPERP a b c d\nPARALELO c d a b\nFIJO a\n";
        let c = croquis();
        crate::codigo_w::leer(w, c).unwrap();
        let antes = recta_mas_corta(c);
        assert_eq!(nuevo::<Resolutor>().resolver(c), Resultado::Conflicto);
        assert_eq!(recta_mas_corta(c), antes);
    }

    #[test]
    fn la_raiz_y_el_cociente_en_enteros() {
        for x in [Q64::de_entero(2), Q64::de_fraccion(1, 1000), Q64::de_entero(12345), Q64::de_fraccion(1, 4)] {
            let r = raiz(x.0);
            // La raíz del Q64 más cercano: (r − 1)² ≤ x·2⁶⁴ ≤ (r + 1)², en 256 bits.
            let v = Ancho::mul(x.0, UNO);
            assert!(Ancho::mul(r - 1, r - 1) <= v && Ancho::mul(r + 1, r + 1) >= v, "{x:?}: {r}");
        }
        assert_eq!(raiz(Q64::de_fraccion(1, 4).0), Q64::MEDIO.0);
        // 2⁶⁴/3 = 6 148 914 691 236 517 205,33…
        assert_eq!(div(Q64::de_entero(1).0, Q64::de_entero(3).0), Some(6_148_914_691_236_517_205), "1/3, redondeado");
        assert_eq!(div(Q64::de_entero(-1).0, Q64::de_entero(3).0), Some(-6_148_914_691_236_517_205));
        assert_eq!(div(UNO, 0), None);
        assert_eq!(mul(i128::MAX, 2 * UNO), None, "lo que no entra, no entra");
    }

    #[test]
    fn rectangulo_acotado_queda_definido() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let (p, _) = rectangulo(c);
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!(c.estado, Estado::Subdefinido);
        assert_eq!(c.grados_libres, 4, "posición (2) + ancho + alto");
        // Las relaciones lineales, al bit (el pulido del resolutor).
        assert_eq!(c.p(p[0]).y, c.p(p[1]).y);
        assert_eq!(c.p(p[1]).x, c.p(p[2]).x);
        // Anclar una esquina y acotar: totalmente definido.
        c.puntos[p[0] as usize].fijo = true;
        c.agregar_restriccion(Tipo::DistanciaH { a: p[0], b: p[1], v: q(80), signo: 1 }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::DistanciaV { a: p[0], b: p[3], v: q(40), signo: 1 }, Punto2::ORIGEN);
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!(c.estado, Estado::Definido, "libres: {}", c.grados_libres);
        let d = c.p(p[2]) - c.p(p[0]);
        assert!(cerca(d.x, q(80)) && cerca(d.y, q(40)), "{d:?}");
        assert!((0..4).all(|i| c.puntos[p[i] as usize].definido));
    }

    #[test]
    fn subdefinido_marca_lo_que_se_puede_mover() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let (p, _) = rectangulo(c);
        c.puntos[p[0] as usize].fijo = true;
        c.agregar_restriccion(Tipo::DistanciaH { a: p[0], b: p[1], v: q(80), signo: 1 }, Punto2::ORIGEN);
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!((c.estado, c.grados_libres), (Estado::Subdefinido, 1), "falta el alto");
        assert!(c.puntos[p[1] as usize].definido, "el ancho está acotado y la base es horizontal");
        assert!(!c.puntos[p[2] as usize].definido && !c.puntos[p[3] as usize].definido);
    }

    #[test]
    fn conflicto_no_mueve_nada() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let a = c.agregar_punto(pt(0, 0)).unwrap();
        let b = c.agregar_punto(pt(10, 0)).unwrap();
        c.agregar_linea(a, b, 0).unwrap();
        c.puntos[a as usize].fijo = true;
        c.agregar_restriccion(Tipo::Distancia { a, b, v: q(30) }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Distancia { a, b, v: q(20) }, Punto2::ORIGEN);
        assert_eq!(r.resolver(c), Resultado::Conflicto);
        assert_eq!(c.estado, Estado::Conflicto);
        assert_eq!(c.p(b), pt(10, 0), "queda como estaba");
    }

    fn grados(v: Q64) -> Q64 {
        v.mul_div(Q64::de_entero(180), Q64::PI)
    }

    #[test]
    fn paralelo_perpendicular_igual_y_angulo() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let a = c.agregar_punto(pt(0, 0)).unwrap();
        let b = c.agregar_punto(pt(10, 1)).unwrap();
        let d = c.agregar_punto(pt(2, 5)).unwrap();
        let e = c.agregar_punto(pt(13, 7)).unwrap();
        let f = c.agregar_punto(pt(20, 0)).unwrap();
        let l1 = c.agregar_linea(a, b, 0).unwrap();
        let l2 = c.agregar_linea(d, e, 0).unwrap();
        let l3 = c.agregar_linea(b, f, 0).unwrap();
        c.agregar_restriccion(Tipo::Paralelo { e1: l1, e2: l2 }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Igual { e1: l1, e2: l2 }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Angulo { e1: l1, e2: l3, v: Q64::PI_4 }, Punto2::ORIGEN);
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let (u, w) = (c.p(b) - c.p(a), c.p(e) - c.p(d));
        assert!(u.normalizar().cruz(&w).abs() < Q64::de_fraccion(1, 10_000), "paralelas");
        assert!(cerca(u.longitud(), w.longitud()), "iguales");
        let ang = (c.p(f) - c.p(b)).angulo() - u.angulo();
        assert!((grados(ang) - q(45)).abs() < Q64::de_fraccion(1, 1000), "{:?}", grados(ang));
        // Perpendicular en vez del ángulo.
        c.quitar_restriccion(2);
        c.agregar_restriccion(Tipo::Perpendicular { e1: l1, e2: l3 }, Punto2::ORIGEN);
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let (u, v) = (c.p(b) - c.p(a), c.p(f) - c.p(b));
        assert!(u.normalizar().punto(&v).abs() < Q64::de_fraccion(1, 10_000));
    }

    #[test]
    fn circulos_tangentes_concentricos_y_radios() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let a = c.agregar_punto(pt(-50, 0)).unwrap();
        let b = c.agregar_punto(pt(50, 3)).unwrap();
        let linea = c.agregar_linea(a, b, 0).unwrap();
        c.puntos[a as usize].fijo = true;
        c.agregar_restriccion(Tipo::Horizontal { a, b }, Punto2::ORIGEN);
        let c1 = c.agregar_punto(pt(0, 14)).unwrap();
        let k1 = c.agregar_circulo(c1, q(9), 0).unwrap();
        let c2 = c.agregar_punto(pt(1, 15)).unwrap();
        let k2 = c.agregar_circulo(c2, q(4), 0).unwrap();
        c.agregar_restriccion(Tipo::Diametro { e: k1, v: q(20) }, Punto2::ORIGEN);
        let s = crate::restriccion::signo_tangente(c, linea, k1);
        assert_eq!(s, 1, "el centro está a la izquierda de a→b");
        c.agregar_restriccion(Tipo::Tangente { e1: linea, e2: k1, signo: s }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Concentrico { e1: k1, e2: k2 }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Radio { e: k2, v: q(3) }, Punto2::ORIGEN);
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert!(cerca(c.radio(k1), q(10)) && cerca(c.radio(k2), q(3)));
        assert!(cerca(c.p(c1).y, q(10)), "tangente a y=0 con radio 10: {:?}", c.p(c1));
        assert!(c.p(c1).distancia(&c.p(c2)) < Q64::de_fraccion(1, 10_000));
        assert!(c.entidades[k1 as usize].radio_definido && c.entidades[k2 as usize].radio_definido);
        assert!(c.puntos[b as usize].definido == false, "el largo de la línea está libre");
        // Dos círculos tangentes por fuera.
        let c3 = c.agregar_punto(pt(30, 12)).unwrap();
        let k3 = c.agregar_circulo(c3, q(5), 0).unwrap();
        c.agregar_restriccion(Tipo::Tangente { e1: k1, e2: k3, signo: 1 }, Punto2::ORIGEN);
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert!(cerca(c.p(c1).distancia(&c.p(c3)), c.radio(k1) + c.radio(k3)));
    }

    #[test]
    fn simetria_punto_medio_sobre_y_distancia_a_linea() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let a = c.agregar_punto(pt(0, -20)).unwrap();
        let b = c.agregar_punto(pt(1, 20)).unwrap();
        let eje = c.agregar_linea(a, b, 0).unwrap();
        c.entidades[eje as usize].construccion = true;
        let p = c.agregar_punto(pt(-7, 3)).unwrap();
        let q2 = c.agregar_punto(pt(9, 5)).unwrap();
        c.agregar_linea(p, q2, 0).unwrap();
        c.agregar_restriccion(Tipo::Simetrico { p, q: q2, e: eje }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::DistanciaPuntoLinea { p: q2, e: eje, v: q(12), signo: -1 }, Punto2::ORIGEN);
        let m = c.agregar_punto(pt(3, 9)).unwrap();
        c.agregar_punto_suelto(m, 0).unwrap();
        c.agregar_restriccion(Tipo::PuntoMedio { p: m, e: eje }, Punto2::ORIGEN);
        let s = c.agregar_punto(pt(5, 30)).unwrap();
        c.agregar_punto_suelto(s, 0).unwrap();
        c.agregar_restriccion(Tipo::EnEntidad { p: s, e: eje }, Punto2::ORIGEN);
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let (pa, pb) = (c.p(a), c.p(b));
        let n = (pb - pa).normalizar();
        let mid = Punto2::new((c.p(p).x + c.p(q2).x).mul(Q64::MEDIO), (c.p(p).y + c.p(q2).y).mul(Q64::MEDIO));
        assert!(n.cruz(&(mid - pa)).abs() < Q64::de_fraccion(1, 10_000), "el medio de p-q en el eje");
        assert!(n.punto(&(c.p(q2) - c.p(p))).abs() < Q64::de_fraccion(1, 10_000), "p-q perpendicular al eje");
        assert!(cerca(n.cruz(&(c.p(q2) - pa)), q(-12)), "q a 12 mm a la derecha");
        let medio_eje = Punto2::new((pa.x + pb.x).mul(Q64::MEDIO), (pa.y + pb.y).mul(Q64::MEDIO));
        assert!(c.p(m).distancia(&medio_eje) < Q64::de_fraccion(1, 10_000));
        assert!(n.cruz(&(c.p(s) - pa)).abs() < Q64::de_fraccion(1, 10_000));
    }

    #[test]
    fn arcos_conservan_el_radio_y_arrastrar_respeta_todo() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let cc = c.agregar_punto(pt(0, 0)).unwrap();
        let a = c.agregar_punto(pt(10, 0)).unwrap();
        let b = c.agregar_punto(pt(0, 12)).unwrap(); // radio desparejo a propósito
        let arco = c.agregar_arco(cc, a, b, 0).unwrap();
        c.puntos[cc as usize].fijo = true;
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert!(cerca(c.p(a).distancia(&c.p(cc)), c.p(b).distancia(&c.p(cc))), "|a−c| = |b−c|");
        c.agregar_restriccion(Tipo::Radio { e: arco, v: q(20) }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Horizontal { a: cc, b: a }, Punto2::ORIGEN);
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert!(cerca(c.radio(arco), q(20)) && cerca(c.p(a).y, Q64::CERO));
        assert_eq!(c.grados_libres, 1, "solo falta el ángulo del extremo b");
        // Arrastrar b: se mueve sobre la circunferencia.
        assert_eq!(r.arrastrar(c, b, pt(-30, 30)), Resultado::Resuelto);
        assert!(cerca(c.p(b).distancia(&c.p(cc)), q(20)), "{:?}", c.p(b));
        let dir = (c.p(b) - c.p(cc)).normalizar();
        assert!(dir.x < Q64::CERO && dir.y > Q64::CERO, "quedó del lado del ratón: {dir:?}");
        // a está definido: arrastrarlo no lo mueve.
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let antes = c.p(a);
        let res = r.arrastrar(c, a, pt(5, 5));
        assert_eq!(res, Resultado::Conflicto);
        assert_eq!(c.p(a), antes);
        // Un punto anclado tampoco.
        assert_eq!(r.arrastrar(c, cc, pt(1, 1)), Resultado::Conflicto);
    }

    #[test]
    fn grupos_independientes_y_rendimiento() {
        // 60 rectángulos sueltos: 60 grupos chicos, se resuelven rápido.
        let c = croquis();
        let r = nuevo::<Resolutor>();
        for k in 0..60 {
            let o = Punto2::new(q(k * 100), q(3));
            let p: [u16; 4] = core::array::from_fn(|i| {
                let d = [pt(0, 0), pt(41, 2), pt(40, 21), pt(-1, 20)][i];
                c.agregar_punto(o + d).unwrap()
            });
            for i in 0..4 {
                c.agregar_linea(p[i], p[(i + 1) % 4], 0).unwrap();
            }
            c.puntos[p[0] as usize].fijo = true;
            c.agregar_restriccion(Tipo::Horizontal { a: p[0], b: p[1] }, Punto2::ORIGEN);
            c.agregar_restriccion(Tipo::Horizontal { a: p[3], b: p[2] }, Punto2::ORIGEN);
            c.agregar_restriccion(Tipo::Vertical { a: p[1], b: p[2] }, Punto2::ORIGEN);
            c.agregar_restriccion(Tipo::Vertical { a: p[0], b: p[3] }, Punto2::ORIGEN);
            c.agregar_restriccion(Tipo::DistanciaH { a: p[0], b: p[1], v: q(50), signo: 1 }, Punto2::ORIGEN);
            c.agregar_restriccion(Tipo::DistanciaV { a: p[0], b: p[3], v: q(25), signo: 1 }, Punto2::ORIGEN);
        }
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!(c.estado, Estado::Definido);
    }
}
