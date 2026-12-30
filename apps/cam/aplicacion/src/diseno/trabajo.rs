//! El trabajo del CAM: un bloque de material al que solo se le quita.
//!
//! - El material es el primer volumen de la pieza.
//! - Un sketch vive en una cara: de las seis del bloque (con el cero en su
//!   esquina, como la máquina al mecanizarla) o de una que dejó un maquinado.
//! - Un maquinado es un contorno del sketch con su profundidad: `Corte` quita
//!   lo de adentro; `Saliente`, lo de alrededor (los contornos del sketch con
//!   la misma profundidad se conservan juntos).
//! - Nada se pierde callado: un maquinado sin contorno o un sketch sin cara
//!   dejan la pieza marcada (`masa::Tope`).

use cam_biblioteca::material::GrupoMaterial;
use super::*;
use cam_biblioteca::proceso::CaraMecanizado;

/// La «hoja» de la que salen las caras del bloque.
pub(super) const HOJA_BLOQUE: usize = 255;
/// Las tres primeras hojas son de los archivos anteriores: los sketchs van después.
pub(super) const PRIMER_SKETCH: usize = 3;
const _: () = assert!(MAX_HOJAS < HOJA_BLOQUE);

/// Materiales que se ofrecen (los nuevos van al final: el archivo los nombra, pero el orden
/// de la lista no cambia).
pub const MATERIALES: [&str; 11] =
    ["MDF", "Contrachapado", "Madera blanda", "Madera dura", "Acrílico", "PVC", "Aluminio", "Latón", "Fundición", "Acero", "Acero inoxidable"];
/// El grupo de cada material de [`MATERIALES`]: manda en los datos de corte y el refrigerante.
pub const GRUPOS_MATERIALES: [GrupoMaterial; 11] = {
    use GrupoMaterial::*;
    [Madera, Madera, Madera, Madera, Plastico, Plastico, Aluminio, Cobre, Fundicion, Acero, Inoxidable]
};
/// Las medidas más grandes que se aceptan (mm).
const MEDIDA_MAXIMA: i64 = 10_000;

pub(super) const ETIQUETAS: [&str; 3] = ["Largo X (mm)", "Ancho Y (mm)", "Espesor Z (mm)"];

/// El material del trabajo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Bloque {
    /// Índice en [`MATERIALES`].
    pub tipo: u8,
    pub largo: Q64,
    pub ancho: Q64,
    pub espesor: Q64,
}

impl Default for Bloque {
    fn default() -> Self {
        Self { tipo: 0, largo: Q64::de_entero(300), ancho: Q64::de_entero(200), espesor: Q64::de_entero(18) }
    }
}

impl Bloque {
    pub fn material(&self) -> &'static str {
        MATERIALES[(self.tipo as usize).min(MATERIALES.len() - 1)]
    }

    /// El grupo de su material.
    pub fn grupo(&self) -> GrupoMaterial {
        GRUPOS_MATERIALES[(self.tipo as usize).min(MATERIALES.len() - 1)]
    }

    pub(super) fn esquinas(&self) -> [Punto3; 8] {
        core::array::from_fn(|k| {
            let v = |bit: usize, m: Q64| if k & bit == 0 { Q64::CERO } else { m };
            Punto3::new(v(1, self.largo), v(2, self.ancho), v(4, self.espesor))
        })
    }

    /// El marco de una cara: los ejes de la máquina al mecanizarla y el origen
    /// en su esquina, sobre la cara.
    fn soporte(&self, cara: CaraMecanizado) -> Soporte {
        let e = Diseno::ejes_cara(cara);
        let eje = |k: usize| Vector3::new(e[k][0], e[k][1], e[k][2]);
        let m = [self.largo, self.ancho, self.espesor];
        let o = |i: usize| if e[0][i] < Q64::CERO || e[1][i] < Q64::CERO || e[2][i] > Q64::CERO { m[i] } else { Q64::CERO };
        Soporte { o: Punto3::new(o(0), o(1), o(2)), u: eje(0), v: eje(1), w: eje(2) }
    }

    /// Lo que ocupa el bloque visto en un marco.
    fn silueta(&self, sp: &Soporte) -> (Punto2, Punto2) {
        let es = self.esquinas();
        let p = sp.local(es[0]);
        es.iter().fold((p, p), |(lo, hi), &q| {
            let l = sp.local(q);
            (Punto2::new(lo.x.min(l.x), lo.y.min(l.y)), Punto2::new(hi.x.max(l.x), hi.y.max(l.y)))
        })
    }
}

/// Un bit por maquinado de cada hoja.
#[derive(Copy, Clone)]
pub(super) struct Marcas([[u64; extrusion::MAX_EXTRUSIONES / 64]; MAX_HOJAS]);

impl Marcas {
    pub const NINGUNA: Marcas = Marcas([[0; extrusion::MAX_EXTRUSIONES / 64]; MAX_HOJAS]);

    pub fn es(&self, h: usize, k: usize) -> bool {
        self.0[h][k / 64] >> (k % 64) & 1 == 1
    }

    pub fn poner(&mut self, h: usize, k: usize, si: bool) {
        let m = 1u64 << (k % 64);
        if si { self.0[h][k / 64] |= m } else { self.0[h][k / 64] &= !m }
    }

    pub fn alguna(&self) -> bool {
        self.0.iter().flatten().any(|&p| p != 0)
    }
}

/// La cara del bloque que es esa cara del primer volumen.
pub(super) fn cara_del_bloque(cara: u32) -> Option<CaraMecanizado> {
    use CaraMecanizado as C;
    // Los lados siguen el rectángulo del bloque: y = 0, x = L, y = A, x = 0.
    Some(match cara {
        0 => C::Abajo,
        1 => C::Arriba,
        2 => C::Frente,
        3 => C::Derecha,
        4 => C::Atras,
        5 => C::Izquierda,
        _ => return None,
    })
}

pub(super) fn clave_cara(c: CaraMecanizado) -> &'static str {
    use CaraMecanizado as C;
    match c {
        C::Arriba => "arriba",
        C::Abajo => "abajo",
        C::Frente => "frente",
        C::Atras => "atras",
        C::Izquierda => "izquierda",
        C::Derecha => "derecha",
    }
}

pub(super) fn nombre_cara(c: CaraMecanizado) -> &'static str {
    use CaraMecanizado as C;
    match c {
        C::Arriba => "cara de arriba",
        C::Abajo => "cara de abajo",
        C::Frente => "cara del frente",
        C::Atras => "cara de atrás",
        C::Izquierda => "cara izquierda",
        C::Derecha => "cara derecha",
    }
}

/// La ficha del material: cuál y sus tres medidas. El título, la lista de los materiales y el
/// nombre de cada medida son del panel ([`super::panel`]); los tres campos, de acá.
/// Los tres campos de las medidas, declarados (del catálogo: los lleva el director).
static MEDIDAS: Relaciones<3, 0> = solo_lineas();

pub(super) struct FichaMaterial {
    pub tipo: usize,
    pub campos: LineasFijas<3>,
    pub foco: usize,
}

impl FichaMaterial {
    pub fn nueva() -> Self {
        Self { tipo: 0, campos: LineasFijas::cargar(&MEDIDAS), foco: 0 }
    }

    fn cargar(&mut self, b: &Bloque) {
        self.tipo = b.tipo as usize;
        for (e, v) in [b.largo, b.ancho, b.espesor].into_iter().enumerate() {
            self.campos.poner(e as u8, texto_q(v, 3).como_str());
        }
        self.enfocar(0);
    }

    pub fn enfocar(&mut self, i: usize) {
        self.foco = i;
        self.campos.enfocar(Some(i as u8));
    }

    /// La lista de los materiales, con la ficha arriba a la izquierda en (`x`, `y`) y `w` de ancho.
    pub fn rect_material(x: i32, y: i32, w: u32) -> Rect {
        Rect::new(x, y + 22, w, 26)
    }

    /// El campo de la medida `i` (su nombre va 20 píxeles arriba).
    pub fn rect_medida(i: usize, x: i32, y: i32, w: u32) -> Rect {
        Rect::new(x, y + 22 + 34 + 24 + i as i32 * 54, w, 28)
    }

    /// La medida en la que cae `p`, si cae en una.
    pub fn medida_en(&self, p: Point2D, x: i32, y: i32, w: u32) -> Option<usize> {
        (0..3).find(|&i| Self::rect_medida(i, x, y, w).contains(p))
    }

    /// Los tres campos de las medidas.
    pub fn dibujar(&self, s: &Surface, p: &Paleta, x: i32, y: i32, w: u32) {
        for i in 0..3 {
            self.campos.dibujar_en(s, p, i as u8, Self::rect_medida(i, x, y, w), "");
        }
    }
}

/// Lo que espera el clic en una cara.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum EsperaCara {
    Nada,
    /// Entrar al sketch de esa cara y, si se pidió, seguir con la herramienta.
    Sketch(Option<Herramienta>),
}

impl<'a> Diseno<'a> {
    // ── Material ─────────────────────────────────────────────────────

    /// El material del trabajo (`None`: archivo anterior, sin material).
    pub fn bloque(&self) -> Option<Bloque> {
        self.bloque
    }

    /// Trabajo nuevo: el bloque de material, a la vista, sin sketchs.
    pub fn nuevo_trabajo(&mut self, bloque: Bloque) {
        self.limpiar();
        self.bloque = Some(bloque);
        self.reiniciar_estado();
        self.encuadrar_3d();
    }

    pub(super) fn encuadrar_3d(&mut self) {
        self.vista3d = false; // para que encuadre de nuevo
        self.fijar_3d(true);
        self.n_sel3d = 0;
    }

    /// Abre la ficha del material.
    pub fn abrir_material(&mut self) {
        let Some(b) = self.bloque else {
            self.avisar("Este archivo es anterior y no tiene material. Nuevo arranca un trabajo con material.", true);
            return;
        };
        self.terminar();
        self.fijar_3d(true);
        self.esperando_cara = EsperaCara::Nada;
        self.ficha.cargar(&b);
        self.entrada = Entrada::Material;
        self.aviso = TextoFijo::vacio();
    }

    /// Lee la ficha. `false`: queda abierta para corregir.
    pub(super) fn aplicar_material(&mut self) -> bool {
        let mut m = [Q64::CERO; 3];
        for (i, v) in m.iter_mut().enumerate() {
            match Q64::leer(self.ficha.campos.campo(i as u8).texto().trim().replace_coma().como_bytes()) {
                Some(x) if x > Q64::CERO && x <= Q64::de_entero(MEDIDA_MAXIMA) => *v = x,
                _ => {
                    let mut t: TextoFijo<96> = TextoFijo::vacio();
                    let _ = write!(t, "{}: un número entre 0 y {}.", ETIQUETAS[i], MEDIDA_MAXIMA);
                    self.avisar(t.como_str(), true);
                    self.ficha.enfocar(i);
                    return false;
                }
            }
        }
        self.cambiar_material(Bloque { tipo: self.ficha.tipo as u8, largo: m[0], ancho: m[1], espesor: m[2] });
        true
    }

    /// Cambia el material: los sketchs siguen en sus caras y los pasantes, pasantes. Las esquinas
    /// de cada cara siguen al borde nuevo, y con ellas lo que está acotado desde ellas.
    pub fn cambiar_material(&mut self, b: Bloque) {
        if self.bloque != Some(b) {
            let antes: [Option<[Punto2; 4]>; MAX_HOJAS] = core::array::from_fn(|h| if self.es_sketch(h) { self.esquinas_cara(h) } else { None });
            self.bloque = Some(b);
            for (h, viejas) in antes.iter().enumerate() {
                let (Some(viejas), Some(nuevas)) = (*viejas, self.esquinas_cara(h)) else { continue };
                let c: &mut Croquis = if h == self.hoja { &mut *self.croquis } else { &mut *self.guardados[h] };
                for (v, n) in viejas.iter().zip(nuevas) {
                    if let Some(i) = c.punto_cercano(*v, Q64::EPSILON).filter(|&i| c.puntos[i as usize].fijo) {
                        c.puntos[i as usize].p = n;
                    }
                }
                self.resolutor.resolver(c);
            }
            self.confirmar();
            if self.vista3d {
                self.encuadrar_3d();
            } else {
                self.encuadrar();
            }
        }
    }

    // ── Sketchs ──────────────────────────────────────────────────────

    /// ¿Se está adentro de un sketch?
    pub fn en_sketch(&self) -> bool {
        self.bloque.is_some() && !self.vista3d && self.hoja >= PRIMER_SKETCH
    }

    pub(super) fn es_sketch(&self, h: usize) -> bool {
        (PRIMER_SKETCH..self.n_hojas).contains(&h) && self.borradas & (1 << h) == 0
    }

    /// Número del sketch en el árbol (cuenta los que están).
    pub(super) fn numero_sketch(&self, h: usize) -> usize {
        (PRIMER_SKETCH..h).filter(|&q| self.es_sketch(q)).count() + 1
    }

    /// Dónde está un sketch, dicho.
    pub(super) fn lugar_sketch(&self, h: usize) -> TextoFijo<40> {
        let mut t: TextoFijo<40> = TextoFijo::vacio();
        match self.apoyos[h] {
            Apoyo::Bloque(c) => t.agregar(nombre_cara(c)),
            Apoyo::Cara { hoja, k, .. } => {
                let _ = write!(t, "piso de {}", self.nombre_maquinado(hoja as usize, k as usize).como_str());
            }
            Apoyo::Lado { hoja, k, .. } => {
                let _ = write!(t, "pared de {}", self.nombre_maquinado(hoja as usize, k as usize).como_str());
            }
            Apoyo::Plano(p) => t.agregar(p.nombre()),
        }
        t
    }

    /// Entra al sketch `h` y nada más que a él.
    pub fn editar_sketch(&mut self, h: usize) -> bool {
        if !self.es_sketch(h) {
            return false;
        }
        self.terminar();
        self.esperando_cara = EsperaCara::Nada;
        self.sel_maquinado = None;
        self.fijar_hoja(h);
        self.fijar_3d(false);
        self.n_sel = 0;
        self.encuadrar();
        true
    }

    /// Sale del sketch al bloque.
    pub fn terminar_sketch(&mut self) {
        self.terminar();
        self.n_sel = 0;
        self.n_sel3d = 0;
        self.fijar_3d(true);
    }

    /// Entra al sketch de una cara del bloque (lo crea si no está).
    pub fn sketch_en_bloque(&mut self, cara: CaraMecanizado) -> bool {
        self.bloque.is_some() && self.sketch_en(Apoyo::Bloque(cara))
    }

    pub(super) fn sketch_en(&mut self, apoyo: Apoyo) -> bool {
        if let Some(h) = (PRIMER_SKETCH..self.n_hojas).find(|&h| self.apoyos[h] == apoyo) {
            if self.borradas & (1 << h) == 0 {
                return self.editar_sketch(h);
            }
        }
        let modificado = self.modificado;
        let Some(h) = self.hoja_en(apoyo) else {
            self.avisar("No entran más sketchs en el trabajo.", true);
            return false;
        };
        self.borradas &= !(1 << h);
        self.terminar();
        self.esperando_cara = EsperaCara::Nada;
        // Crear un sketch es un paso que se deshace; entrar a uno, no.
        self.entrar_en_hoja(h, Paso::Cambio);
        self.fijar_3d(false);
        self.encuadrar();
        self.modificado = modificado;
        self.tocar();
        true
    }

    /// Botón Sketch: con una cara elegida entra; si no, espera el clic.
    pub fn nuevo_sketch(&mut self) {
        self.pedir_cara(None);
    }

    pub(super) fn pedir_cara(&mut self, herramienta: Option<Herramienta>) {
        let habia_cara = self.vista3d && self.sel3d[..self.n_sel3d].iter().any(|s| matches!(s, Sel3::Cara(_)));
        if habia_cara && self.croquis_en_cara_elegida() {
            if let Some(h) = herramienta {
                self.accion(Accion::Herr(h));
            }
            return;
        }
        self.terminar();
        self.fijar_3d(true);
        self.n_sel3d = 0;
        self.esperando_cara = EsperaCara::Sketch(herramienta);
        if !habia_cara {
            // Si la elegida no servía (curva), queda su aviso.
            self.avisar("Hacé clic en la cara del material donde va el sketch. Esc cancela.", false);
        }
    }

    /// El clic que esperaba la cara.
    pub(super) fn seguir_cara(&mut self) {
        let EsperaCara::Sketch(herramienta) = self.esperando_cara else { return };
        if !matches!(self.sel3d[..self.n_sel3d].first(), Some(Sel3::Cara(_))) {
            return; // afuera o una arista: sigue esperando
        }
        if self.croquis_en_cara_elegida() {
            if let Some(h) = herramienta {
                self.accion(Accion::Herr(h));
            }
        } else {
            self.n_sel3d = 0; // curva: el aviso queda y sigue esperando
        }
    }

    /// Borra un sketch entero (no, si otro se apoya en él).
    pub(super) fn borrar_sketch(&mut self, h: usize) {
        if !self.es_sketch(h) {
            return;
        }
        if let Some(otro) = (PRIMER_SKETCH..self.n_hojas).find(|&q| q != h && self.es_sketch(q) && self.se_apoya_en(q, h, None)) {
            let mut t: TextoFijo<120> = TextoFijo::vacio();
            let _ = write!(t, "No se borra: el Sketch {} está en una cara suya. Borrá ese primero.", self.numero_sketch(otro));
            self.avisar(t.como_str(), true);
            return;
        }
        self.entrar_en_hoja(h, Paso::Entrada);
        vaciar_croquis(self.croquis, true);
        let mut i = 0;
        while i < self.n_biseles {
            if self.biseles[i].hoja as usize == h {
                self.biseles.copy_within(i + 1..self.n_biseles, i);
                self.n_biseles -= 1;
            } else {
                i += 1;
            }
        }
        for k in 0..extrusion::MAX_EXTRUSIONES {
            self.pasante.poner(h, k, false);
        }
        self.borradas |= 1 << h;
        self.buscar_origen();
        self.sel_maquinado = None;
        self.confirmar();
        self.fijar_3d(true);
        self.avisar("Sketch borrado. Ctrl+Z lo trae de vuelta.", false);
    }

    /// ¿El sketch `q` está en una cara de la hoja `h` (del maquinado `k`, si se da)?
    pub(super) fn se_apoya_en(&self, q: usize, h: usize, k: Option<usize>) -> bool {
        match self.apoyos[q] {
            Apoyo::Cara { hoja, k: kp, .. } | Apoyo::Lado { hoja, k: kp, .. } => hoja as usize == h && k.is_none_or(|k| k == kp as usize),
            Apoyo::Bloque(_) | Apoyo::Plano(_) => false,
        }
    }

    pub(super) fn sostiene_un_sketch(&self, h: usize, k: usize) -> bool {
        (PRIMER_SKETCH..self.n_hojas).any(|q| self.es_sketch(q) && self.se_apoya_en(q, h, Some(k)))
    }

    /// La cara de la que cuelga el sketch sigue estando.
    pub(super) fn apoyo_entero(&self, h: usize) -> bool {
        let (padre, k, figura) = match self.apoyos[h] {
            Apoyo::Bloque(_) | Apoyo::Plano(_) => return true,
            Apoyo::Cara { hoja, k, .. } => (hoja as usize, k as usize, None),
            Apoyo::Lado { hoja, k, figura } => (hoja as usize, k as usize, Some(figura)),
        };
        if !self.es_sketch(padre) || padre >= h {
            return false;
        }
        let c = self.croquis_de_hoja(padre);
        if k >= c.n_extrusiones || !c.extrusion_valida(k) {
            return false;
        }
        let Some(f) = figura else { return true };
        let mut t = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        let recta = c.entidades.get(f as usize).is_some_and(|e| e.viva()) && matches!(c.forma(f), Forma::Linea { .. });
        recta && extrusion::contorno(c, c.extrusiones[k].semilla, &mut t).is_some_and(|n| t[..n].iter().any(|x| x.e == f))
    }

    pub(super) fn soporte_bloque(&self, cara: CaraMecanizado) -> Soporte {
        self.bloque.map_or(Soporte::de(Plano::Superior), |b| b.soporte(cara))
    }

    /// Lo que ocupa el bloque en el sketch que se edita.
    /// Las cuatro esquinas de la cara del material donde está la hoja `h`, en su sketch. `None`
    /// si la hoja no está en una cara del material.
    pub(super) fn esquinas_cara(&self, h: usize) -> Option<[Punto2; 4]> {
        let b = self.bloque?;
        if !matches!(self.apoyos.get(h), Some(Apoyo::Bloque(_))) {
            return None;
        }
        let (lo, hi) = b.silueta(&self.soporte(h));
        Some([lo, Punto2::new(hi.x, lo.y), hi, Punto2::new(lo.x, hi.y)])
    }

    /// Las aristas de la cara, líneas de referencia del sketch activo: se eligen para acotar
    /// desde ellas (de este borde tanto, de este otro tanto). Son de construcción (no se
    /// maquinan) y sus extremos son las esquinas, fijas: al cambiar el material siguen al borde.
    pub(super) fn fijar_aristas(&mut self) {
        let Some(esquinas) = self.esquinas_cara(self.hoja) else { return };
        let mut k = [0u16; 4];
        for (k, q) in k.iter_mut().zip(esquinas) {
            let Some(i) = self.croquis.punto_cercano(q, Q64::EPSILON).or_else(|| self.croquis.agregar_punto(q)) else { return };
            self.croquis.puntos[i as usize].fijo = true;
            *k = i;
        }
        for j in 0..4 {
            let (a, b) = (k[j], k[(j + 1) % 4]);
            let ya = self.croquis.vivos_entidades().any(|e| matches!(self.croquis.forma(e), Forma::Linea { a: x, b: y } if (x, y) == (a, b) || (x, y) == (b, a)));
            if !ya {
                if let Some(e) = self.croquis.agregar_linea(a, b, 0) {
                    self.croquis.entidades[e as usize].construccion = true;
                }
            }
        }
    }

    /// ¿La entidad `e` es una arista de la cara (de las que pone `fijar_aristas`)?
    pub(super) fn es_arista_cara(&self, e: u16, esquinas: &Option<[Punto2; 4]>) -> bool {
        let Some(q) = esquinas else { return false };
        let c = &*self.croquis;
        let en_esquina = |p: u16| c.puntos[p as usize].fijo && q.iter().any(|&v| c.p(p) == v);
        c.entidades[e as usize].construccion && matches!(c.forma(e), Forma::Linea { a, b } if en_esquina(a) && en_esquina(b))
    }

    pub(super) fn silueta_bloque(&self) -> Option<(Punto2, Punto2)> {
        let b = self.bloque?;
        Some(b.silueta(&self.soporte(self.hoja)))
    }

    // ── Maquinados ───────────────────────────────────────────────────

    /// De un sketch, hasta atravesar el bloque.
    pub(super) fn hasta_el_otro_lado(&self, h: usize) -> Q64 {
        let Some(b) = self.bloque else { return Q64::CERO };
        let sp = self.soporte(h);
        b.esquinas().iter().fold(Q64::CERO, |m, &e| m.max(-sp.altura(e)))
    }

    /// Profundidad de un maquinado: la del bloque si es pasante.
    pub(super) fn hondo(&self, h: usize, k: usize) -> Q64 {
        if self.pasante.es(h, k) { self.hasta_el_otro_lado(h) } else { self.croquis_de_hoja(h).extrusiones[k].distancia.abs() }
    }

    /// De dónde a dónde va un volumen en su hoja.
    pub(super) fn rango_de(&self, h: usize, k: usize) -> (Q64, Q64) {
        match self.bloque {
            Some(b) if h == HOJA_BLOQUE => (Q64::CERO, b.espesor),
            Some(_) => (-self.hondo(h, k), Q64::CERO),
            None => self.croquis_de_hoja(h).rango_extrusion(k),
        }
    }

    /// Los maquinados de una misma clase en el sketch (tipo y profundidad) van juntos.
    pub(super) fn misma_clase(&self, h: usize, a: usize, b: usize) -> bool {
        let c = self.croquis_de_hoja(h);
        let (x, y) = (c.extrusiones[a], c.extrusiones[b]);
        let pasante = self.pasante.es(h, a);
        x.tipo == y.tipo && pasante == self.pasante.es(h, b) && (pasante || x.distancia.abs() == y.distancia.abs())
    }

    /// El primero de la clase de `k` (el que la representa).
    pub(super) fn primero_de_clase(&self, h: usize, k: usize) -> usize {
        let c = self.croquis_de_hoja(h);
        (0..k).find(|&j| c.extrusiones[j].viva && self.misma_clase(h, j, k) && c.extrusion_valida(j)).unwrap_or(k)
    }

    /// «Agujero Ø8 pasante», «Rebaje prof. 5»… según qué es la clase de `k`
    /// (el Ø, si todos los de la clase son del mismo).
    pub(super) fn nombre_maquinado(&self, h: usize, k: usize) -> TextoFijo<32> {
        let c = self.croquis_de_hoja(h);
        let x = c.extrusiones[k];
        let radio = |j: usize| if let Forma::Circulo { r, .. } = c.forma(c.extrusiones[j].semilla) { Some(r) } else { None };
        let mut t: TextoFijo<32> = TextoFijo::vacio();
        let pasante = self.pasante.es(h, k);
        match (x.tipo, radio(k)) {
            (TipoExtrusion::Saliente, _) => t.agregar(if pasante { "Contorno" } else { "Relieve" }),
            (_, Some(r)) => {
                t.agregar("Agujero");
                let mismo = (0..c.n_extrusiones).filter(|&j| c.extrusiones[j].viva && self.misma_clase(h, j, k)).all(|j| radio(j) == Some(r));
                if mismo {
                    let _ = write!(t, " Ø{}", texto_q(r + r, 2).como_str());
                }
            }
            (_, None) => t.agregar(if pasante { "Corte" } else { "Rebaje" }),
        }
        if pasante {
            t.agregar(" pasante");
        } else {
            let _ = write!(t, " prof. {}", texto_q(x.distancia.abs(), 2).como_str());
        }
        t
    }

    /// Saca los maquinados de una clase (el dibujo queda).
    pub(super) fn borrar_maquinado(&mut self, h: usize, k: usize) {
        if !self.es_sketch(h) || k >= self.croquis_de_hoja(h).n_extrusiones {
            return;
        }
        let mut quitar = [false; extrusion::MAX_EXTRUSIONES];
        let c = self.croquis_de_hoja(h);
        for j in 0..c.n_extrusiones {
            quitar[j] = c.extrusiones[j].viva && self.misma_clase(h, j, k);
            if quitar[j] && self.sostiene_un_sketch(h, j) {
                self.avisar("No se borra: hay un sketch en una cara suya. Borrá ese sketch primero.", true);
                return;
            }
        }
        self.entrar_en_hoja(h, Paso::Entrada);
        for j in 0..self.croquis.n_extrusiones {
            if quitar[j] {
                self.croquis.extrusiones[j].viva = false;
                self.pasante.poner(h, j, false);
                self.quitar_biseles_de(h, j);
            }
        }
        self.sel_maquinado = None;
        self.n_sel = 0;
        self.confirmar();
        self.avisar("Maquinado borrado: el dibujo queda. Ctrl+Z lo trae de vuelta.", false);
    }

    pub(super) fn quitar_biseles_de(&mut self, h: usize, k: usize) {
        let mut i = 0;
        while i < self.n_biseles {
            if (self.biseles[i].hoja as usize, self.biseles[i].k as usize) == (h, k) {
                self.biseles.copy_within(i + 1..self.n_biseles, i);
                self.n_biseles -= 1;
            } else {
                i += 1;
            }
        }
    }

    /// Elige en su sketch todos los contornos de la clase de `k`.
    pub(super) fn elegir_maquinado(&mut self, h: usize, k: usize) {
        if !self.editar_sketch(h) {
            return;
        }
        for j in 0..self.croquis.n_extrusiones {
            if self.croquis.extrusiones[j].viva && self.misma_clase(h, j, k) {
                let semilla = self.croquis.extrusiones[j].semilla;
                self.elegir(Sel::Entidad(semilla), self.n_sel > 0);
            }
        }
        self.sel_maquinado = Some((h, k));
    }

    /// Aplica un maquinado a los contornos elegidos. Distancia cero lo quita;
    /// el espesor o más es pasante.
    pub(super) fn maquinar(&mut self, tipo: TipoExtrusion, distancia: Q64) -> bool {
        let mut contornos = [0u16; SELECCION_MAX];
        let n = match self.contornos_sel(&mut contornos) {
            Some(n) if n > 0 => n,
            _ => {
                self.avisar("Elegí contornos cerrados del sketch.", true);
                return false;
            }
        };
        if distancia.es_negativo() {
            self.avisar("La profundidad no puede ser negativa: se mide hacia adentro del material.", true);
            return false;
        }
        let h = self.hoja;
        if tipo == TipoExtrusion::Saliente && !matches!(self.apoyos[h], Apoyo::Bloque(_)) {
            self.avisar("Cortar alrededor va en un sketch sobre una cara del material, no adentro de otro maquinado.", true);
            return false;
        }
        if distancia == Q64::CERO {
            for &e in &contornos[..n] {
                if self.croquis.extrusion_de(e).is_some_and(|k| self.sostiene_un_sketch(h, k)) {
                    self.avisar("No se quita: hay un sketch en una cara suya. Borrá ese sketch primero.", true);
                    return false;
                }
            }
            for &e in &contornos[..n] {
                if let Some(k) = self.croquis.extrusion_de(e) {
                    self.croquis.extrusiones[k].viva = false;
                    self.pasante.poner(h, k, false);
                    self.quitar_biseles_de(h, k);
                }
            }
            self.confirmar();
            return true;
        }
        let total = self.hasta_el_otro_lado(h);
        if total <= Q64::CERO {
            self.avisar("De esa cara para adentro no hay material.", true);
            return false;
        }
        let pasante = distancia >= total - Q64::de_fraccion(1, 1000);
        let d = if pasante { total } else { distancia };
        let mut fallo = None;
        let ok = self.intentar(
            |c| {
                for &e in &contornos[..n] {
                    if let Err(x) = c.extruir(e, tipo, Direccion::Negativa, d) {
                        fallo = Some(x);
                        return false;
                    }
                }
                true
            },
            "",
        );
        if let Some(e) = fallo {
            let mut t: TextoFijo<120> = TextoFijo::vacio();
            let _ = write!(t, "No se pudo maquinar: {e}.");
            self.avisar(t.como_str(), true);
        }
        if !ok {
            return false;
        }
        for &e in &contornos[..n] {
            if let Some(k) = self.croquis.extrusion_de(e) {
                self.pasante.poner(h, k, pasante);
            }
        }
        // Es parte del mismo paso.
        self.guardar_pieza();
        self.tocar();
        self.n_sel = 0;
        self.sel_maquinado = None;
        self.fijar_3d(true);
        true
    }

    /// Antes de borrar figuras: un maquinado que se borra entero se va; el que
    /// pierde una parte queda con una figura de las que siguen (y se ve roto
    /// hasta que se cierre). `false`: no se puede borrar.
    pub(super) fn preparar_borrado(&mut self) -> bool {
        let mut fuera = [false; MAX_ENTIDADES];
        for s in &self.seleccion[..self.n_sel] {
            match *s {
                Sel::Entidad(e) => fuera[e as usize] = true,
                Sel::Punto(p) if p != self.origen => {
                    for e in self.croquis.vivos_entidades() {
                        let usa = match self.croquis.forma(e) {
                            Forma::Linea { a, b } => a == p || b == p,
                            Forma::Circulo { c, .. } => c == p,
                            Forma::Arco { c, a, b } => c == p || a == p || b == p,
                            _ => false,
                        };
                        fuera[e as usize] |= usa;
                    }
                }
                _ => {}
            }
        }
        let h = self.hoja;
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        // Cada maquinado tocado: qué figura le queda (`None` = ninguna).
        let mut queda = [None::<Option<u16>>; extrusion::MAX_EXTRUSIONES];
        for k in 0..self.croquis.n_extrusiones {
            let x = self.croquis.extrusiones[k];
            if !x.viva {
                continue;
            }
            let resto = match extrusion::contorno(self.croquis, x.semilla, &mut tramos) {
                Some(n) if tramos[..n].iter().any(|t| fuera[t.e as usize]) => tramos[..n].iter().map(|t| t.e).find(|&e| !fuera[e as usize]),
                None if fuera[x.semilla as usize] => None,
                _ => continue,
            };
            if resto.is_none() && self.sostiene_un_sketch(h, k) {
                self.avisar("No se borra: hay un sketch en una cara de ese maquinado. Borrá ese sketch primero.", true);
                return false;
            }
            queda[k] = Some(resto);
        }
        for (k, q) in queda.iter().enumerate() {
            match *q {
                Some(Some(e)) => self.croquis.extrusiones[k].semilla = e,
                Some(None) => {
                    self.croquis.extrusiones[k].viva = false;
                    self.pasante.poner(h, k, false);
                    self.quitar_biseles_de(h, k);
                }
                None => {}
            }
        }
        true
    }

    // ── Sólido ───────────────────────────────────────────────────────

    /// El bloque y lo que le quita cada sketch.
    pub(super) fn armar_trabajo(&self, b: Bloque, s: &mut crate::masa::Solido, origen: &mut [(u8, u16); crate::masa::MAX_PRISMAS]) {
        use crate::masa::Tope;
        let (l, a, e, o) = (b.largo, b.ancho, b.espesor, Q64::CERO);
        let rect = [[o, o], [l, o], [l, a], [o, a]];
        // Un milímetro y uno de mil: lo que sigue un pasante y el solape de un conservado.
        let (uno, mil) = (Q64::UNO, Q64::de_fraccion(1, 1000));
        if s.agregar_con_grupos(Plano::Superior, rect.into_iter().enumerate().map(|(k, q)| (q, k as u16)), o, e, false) {
            origen[0] = (HOJA_BLOQUE as u8, 0);
        }
        let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
        let mut grupos = [0u16; MAX_POLIGONO];
        for h in PRIMER_SKETCH..self.n_hojas {
            if !self.es_sketch(h) {
                continue;
            }
            if !self.apoyo_entero(h) {
                s.marcar(Tope::Apoyo);
                continue;
            }
            let c = self.croquis_de_hoja(h);
            let sp = self.soporte(h);
            let marco = sp.marco();
            let total = self.hasta_el_otro_lado(h);
            // La vista previa de este sketch: reemplaza a los maquinados que ya tenían esos contornos.
            let mut semillas = [0u16; SELECCION_MAX];
            let previa = if h == self.hoja { self.previa_maquinado(&mut semillas) } else { None };
            let mut reemplazado = [false; extrusion::MAX_EXTRUSIONES];
            if let Some((_, _, n)) = previa {
                for &e in &semillas[..n] {
                    if let Some(k) = c.extrusion_de(e) {
                        reemplazado[k] = true;
                    }
                }
            }
            // Por clase de «alrededor»: el volumen que la quita.
            let mut banda = [u16::MAX; extrusion::MAX_EXTRUSIONES];
            for k in 0..c.n_extrusiones {
                if !c.extrusiones[k].viva || reemplazado[k] {
                    continue;
                }
                if !c.extrusion_valida(k) {
                    s.marcar(Tope::Abierto);
                    continue;
                }
                let n = poligono_con_grupos(c, k, &mut pol, &mut grupos);
                if n == MAX_POLIGONO {
                    s.marcar(Tope::Contorno);
                }
                let n = self.esquinas_previas(h, k, &mut pol, &mut grupos, n);
                let pasante = self.pasante.es(h, k);
                // Un pasante sigue un poco más: sin paredes de espesor cero del otro lado.
                let w0 = if pasante { -total - uno } else { -c.extrusiones[k].distancia.abs() };
                let antes = s.n_prismas;
                if c.extrusiones[k].tipo == TipoExtrusion::Corte {
                    s.agregar_en(marco, (0..n).map(|j| ([pol[j].x, pol[j].y], grupos[j])), w0, o, true);
                    if s.n_prismas > antes {
                        origen[antes] = (h as u8, k as u16);
                    }
                    continue;
                }
                let k0 = self.primero_de_clase(h, k);
                if banda[k0] == u16::MAX {
                    let (lo, hi) = b.silueta(&sp);
                    let (x0, y0, x1, y1) = (lo.x - uno, lo.y - uno, hi.x + uno, hi.y + uno);
                    let caja = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
                    if !s.agregar_en(marco, caja.into_iter().map(|q| (q, 0u16)), w0, o, true) {
                        continue;
                    }
                    banda[k0] = antes as u16;
                    origen[antes] = (h as u8, k0 as u16);
                }
                let i = s.n_prismas;
                if s.agregar_conservado(marco, (0..n).map(|j| ([pol[j].x, pol[j].y], grupos[j])), w0 - mil, mil, banda[k0]) {
                    origen[i] = (h as u8, k as u16);
                }
            }
            let Some((tipo, d, n_previa)) = previa else { continue };
            // Lo que todavía no es: cuenta como del material (no hay maquinado que nombrar).
            let del_bloque = (HOJA_BLOQUE as u8, 0u16);
            let w0 = if d >= total - mil { -total - uno } else { -d };
            let mut banda_previa = u16::MAX;
            for &e in &semillas[..n_previa] {
                let n = poligono_de_semilla(c, e, &mut pol, &mut grupos);
                if n < 3 {
                    continue;
                }
                let puntos = (0..n).map(|j| ([pol[j].x, pol[j].y], grupos[j]));
                let antes = s.n_prismas;
                if tipo == TipoExtrusion::Corte {
                    if s.agregar_en(marco, puntos, w0, o, true) {
                        origen[antes] = del_bloque;
                    }
                    continue;
                }
                if banda_previa == u16::MAX {
                    let (lo, hi) = b.silueta(&sp);
                    let (x0, y0, x1, y1) = (lo.x - uno, lo.y - uno, hi.x + uno, hi.y + uno);
                    let caja = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
                    if !s.agregar_en(marco, caja.into_iter().map(|q| (q, 0u16)), w0, o, true) {
                        break;
                    }
                    banda_previa = antes as u16;
                    origen[antes] = del_bloque;
                }
                let i = s.n_prismas;
                if s.agregar_conservado(marco, puntos, w0 - mil, mil, banda_previa) {
                    origen[i] = del_bloque;
                }
            }
        }
    }

    /// La vista previa del maquinado que se está escribiendo: tipo, profundidad
    /// y cuántos contornos (sus figuras en `semillas`). `None` si no hay.
    pub(super) fn previa_maquinado(&self, semillas: &mut [u16; SELECCION_MAX]) -> Option<(TipoExtrusion, Q64, usize)> {
        let Entrada::Extrusion(tipo) = self.entrada else { return None };
        if self.bloque.is_none() || !self.es_sketch(self.hoja) {
            return None;
        }
        let d = Q64::leer(self.campos.campo(TEXTO).texto().trim().replace_coma().como_bytes())?;
        if d <= Q64::CERO {
            return None;
        }
        if tipo == TipoExtrusion::Saliente && !matches!(self.apoyos[self.hoja], Apoyo::Bloque(_)) {
            return None;
        }
        let n = self.contornos_sel(semillas).filter(|&n| n > 0)?;
        Some((tipo, d, n))
    }

    /// Resume lo que decide la vista previa (0: no hay), para saber si rearmar el sólido.
    pub(super) fn clave_previa(&self) -> u64 {
        if let Entrada::Bisel(chaflan) = self.entrada {
            let mut h = Fnv::nuevo();
            h.u64(0xB15E1 + chaflan as u64);
            for b in self.campos.campo(TEXTO).texto().bytes() {
                h.u64(b as u64);
            }
            let o = &self.previa_bisel;
            for &(hj, k, tapa, figura, _) in &o.tapas[..o.n_tapas] {
                h.u64((hj as u64) << 48 | (k as u64) << 32 | (tapa as u64) << 16 | figura as u64);
            }
            for &(hj, k, e1, e2, _) in &o.esquinas[..o.n_esquinas] {
                h.u64(1 << 63 | (hj as u64) << 48 | (k as u64) << 32 | (e1 as u64) << 16 | e2 as u64);
            }
            return h.0 | 1;
        }
        let Entrada::Extrusion(tipo) = self.entrada else { return 0 };
        if self.bloque.is_none() {
            return 0;
        }
        let mut h = Fnv::nuevo();
        h.u64(1 + tipo as u64);
        h.u64(self.hoja as u64);
        for b in self.campos.campo(TEXTO).texto().bytes() {
            h.u64(b as u64);
        }
        for s in &self.seleccion[..self.n_sel] {
            h.u64(match *s {
                Sel::Entidad(e) => 1 << 32 | e as u64,
                Sel::Punto(p) => 2 << 32 | p as u64,
                _ => 3 << 32,
            });
        }
        h.0 | 1
    }

    // ── Mecanizado ───────────────────────────────────────────────────

    /// A qué profundidad, desde la cara `cara`, está el sketch `h`: 0 el de la cara misma (o el
    /// de la tapa de algo pasante); el de un piso de un maquinado (croquis en cara), la
    /// profundidad de ese piso. `None` si el sketch no se hace desde esa cara.
    /// Todos tienen los mismos ejes que la cara: sus trazos ya están en los de la máquina.
    pub(super) fn hondo_en_cara(&self, h: usize, cara: CaraMecanizado) -> Option<Q64> {
        self.hondo_n(h, cara, MAX_HOJAS)
    }

    fn hondo_n(&self, h: usize, cara: CaraMecanizado, fondo: usize) -> Option<Q64> {
        if h >= self.n_hojas || !self.es_sketch(h) {
            return None;
        }
        match self.apoyos[h] {
            Apoyo::Bloque(c) => (c == cara).then_some(Q64::CERO),
            Apoyo::Cara { hoja, k, .. } => {
                let (padre, k) = (hoja as usize, k as usize);
                if fondo == 0 || padre >= h || k >= extrusion::MAX_EXTRUSIONES {
                    return None;
                }
                // La tapa de algo pasante (la pieza recortada, por ejemplo) está en el plano del
                // sketch de abajo, como la pone el diseño: no se suma nada.
                let x = self.croquis_de_hoja(padre).extrusiones[k];
                let sumar = if self.pasante.es(padre, k) { Q64::CERO } else { x.distancia.abs() };
                Some(self.hondo_n(padre, cara, fondo - 1)? + sumar)
            }
            _ => None,
        }
    }

    /// Para un sketch en la pared de un maquinado de `cara`: cómo va cada eje de la pared (u, v,
    /// w) a los de la cara (la trama con que se escribe). `None` si no es de una pared de esa
    /// cara o si la pared no está alineada con los ejes.
    pub(super) fn trama_pared(&self, h: usize, cara: CaraMecanizado) -> Option<cam_biblioteca::generador::Trama> {
        let Apoyo::Lado { hoja, .. } = *self.apoyos.get(h)? else { return None };
        if !self.es_sketch(h) {
            return None;
        }
        self.hondo_en_cara(hoja as usize, cara)?;
        let (sp, f) = (self.soporte(h), self.soporte_bloque(cara));
        let caras = [f.u, f.v, f.w];
        let punto = |a: Vector3, b: Vector3| a.x.mul(b.x) + a.y.mul(b.y) + a.z.mul(b.z);
        let d = sp.o - f.o;
        let eje = |a: Vector3| {
            (0..3).find_map(|k| {
                let p = punto(caras[k], a);
                let corrido = punto(caras[k], Vector3::new(d.x, d.y, d.z));
                (p == Q64::UNO).then_some((k as u8, 1i8, corrido)).or((p == -Q64::UNO).then_some((k as u8, -1i8, corrido)))
            })
        };
        Some(cam_biblioteca::generador::Trama { ejes: [eje(sp.u)?, eje(sp.v)?, eje(sp.w)?] })
    }

    /// Los sketchs en paredes de los maquinados de `cara`, con su trama.
    pub(super) fn paredes_de_cara(&self, cara: CaraMecanizado) -> impl Iterator<Item = (usize, cam_biblioteca::generador::Trama)> + use<'_, 'a> {
        (PRIMER_SKETCH..self.n_hojas).filter_map(move |h| self.trama_pared(h, cara).map(|t| (h, t)))
    }

    /// Un maquinado en una pared: un vaciado hasta su profundidad en la pared (pasante: hasta
    /// el otro lado).
    pub(super) fn mecanizado_pared(&self, h: usize, k: usize) -> Mecanizado {
        Mecanizado::Vaciado(self.hondo(h, k))
    }

    /// La capa de un maquinado de pared: la de su clase y el número de su sketch («CORTE 5 H4»).
    pub(super) fn nombre_pared(m: Mecanizado, h: usize) -> TextoFijo<24> {
        let mut t = Self::nombre_mecanizado(m, false);
        let _ = write!(t, " H{}", h);
        t
    }

    /// Los sketchs que se hacen desde `cara`, con su profundidad.
    pub(super) fn hojas_de_cara(&self, cara: CaraMecanizado) -> impl Iterator<Item = (usize, Q64)> + use<'_, 'a> {
        (PRIMER_SKETCH..self.n_hojas).filter_map(move |h| self.hondo_en_cara(h, cara).map(|o| (h, o)))
    }

    /// El maquinado `k` del sketch `h` visto desde la cara (con la profundidad del sketch
    /// sumada). En el piso de otro maquinado solo hay cortes (hasta una profundidad o pasantes):
    /// «Cortar alrededor» no se deja hacer ahí.
    pub(super) fn mecanizado_en(&self, h: usize, k: usize, hondo: Q64) -> Option<(Mecanizado, bool)> {
        let (m, rebaje) = self.mecanizado_de(h, k);
        if hondo == Q64::CERO {
            return Some((m, rebaje));
        }
        match m {
            Mecanizado::Vaciado(d) if !rebaje => Some((Mecanizado::Vaciado(hondo + d), false)),
            Mecanizado::InteriorPasante => Some((m, false)),
            _ => None,
        }
    }

    /// Los croquis de la cara que se mecaniza (en un archivo anterior, sin material, el del
    /// plano activo), para el relieve: `f` los recibe todos juntos.
    pub fn con_croquis_de_cara<R>(&self, f: impl FnOnce(&[&Croquis]) -> R) -> R {
        let mut v: [&Croquis; MAX_HOJAS] = [&*self.croquis; MAX_HOJAS];
        let mut n = 0;
        if self.bloque.is_none() {
            n = 1;
        } else {
            for (h, _) in self.hojas_de_cara(self.cara_mec).take(MAX_HOJAS) {
                v[n] = self.croquis_de_hoja(h);
                n += 1;
            }
        }
        f(&v[..n])
    }

    /// La huella del relieve de la cara (sus contornos y sus medidas, en orden): cambia si
    /// cambia algo que mueve la tabla.
    pub fn huella_relieve_cara(&self) -> u64 {
        self.con_croquis_de_cara(|cs| {
            let mut h = Fnv::nuevo();
            let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
            for c in cs {
                for i in 0..c.n_relieves {
                    // Lo en V no mueve la tabla (es otra operación, con su capa).
                    if c.relieves[i].forma == croquis::tallado::TipoForma::EnV {
                        continue;
                    }
                    let n = c.poligono_relieve(i, &mut pol);
                    if n < 3 {
                        continue;
                    }
                    let r = c.relieves[i];
                    h.u64(r.forma as u64 | (r.mezcla as u64) << 8 | (n as u64) << 16);
                    for v in [r.altura, r.base, r.angulo, r.paso] {
                        h.q64(v);
                    }
                    for p in &pol[..n] {
                        h.q64(p.x);
                        h.q64(p.y);
                    }
                    // La imagen: otro archivo (o el mismo, invertido) es otro relieve.
                    if r.forma == croquis::tallado::TipoForma::Imagen {
                        h.bytes(c.imagen.ruta().as_bytes());
                        h.u64(c.imagen.invertir as u64);
                    }
                }
            }
            h.0
        })
    }

    /// ¿La cara que se mecaniza tiene relieve?
    pub fn hay_relieve_cara(&self) -> bool {
        self.con_croquis_de_cara(|cs| cs.iter().any(|c| c.hay_relieve()))
    }

    /// ¿La cara que se mecaniza tiene contornos en V?
    pub fn hay_en_v_cara(&self) -> bool {
        self.con_croquis_de_cara(|cs| cs.iter().any(|c| c.hay_en_v()))
    }

    /// El tope más hondo de los contornos en V de la cara (0: ninguno dice el suyo).
    pub fn tope_en_v_cara(&self) -> Q64 {
        self.con_croquis_de_cara(|cs| cs.iter().map(|c| c.tope_en_v()).fold(Q64::CERO, Q64::max))
    }

    /// Las caras que tienen algo para mecanizar (bit = posición en `CARAS_MECANIZADO`).
    pub fn caras_con_trabajo(&self) -> u8 {
        let mut caras = 0;
        for (i, &cara) in cam_biblioteca::proceso::CARAS_MECANIZADO.iter().enumerate() {
            let hay = self.hojas_de_cara(cara).any(|(h, _)| {
                let c = self.croquis_de_hoja(h);
                (0..c.n_extrusiones).any(|k| c.extrusion_valida(k)) || c.vivos_entidades().next().is_some()
            });
            if hay {
                caras |= 1 << i;
            }
        }
        caras
    }

    /// ¿Hay maquinados que no se hacen desde ninguna cara (en una pared, sobre algo pasante,
    /// un saliente en un piso), o redondeos que todavía no (de algunos lados nomás)?
    pub(super) fn trabajo_necesita_3d(&self) -> bool {
        let fuera = (PRIMER_SKETCH..self.n_hojas).filter(|&h| self.es_sketch(h)).any(|h| {
            if cam_biblioteca::proceso::CARAS_MECANIZADO.iter().any(|&cara| self.trama_pared(h, cara).is_some()) {
                return false;
            }
            let c = self.croquis_de_hoja(h);
            let desde = cam_biblioteca::proceso::CARAS_MECANIZADO.iter().find_map(|&cara| self.hondo_en_cara(h, cara));
            (0..c.n_extrusiones).filter(|&k| c.extrusion_valida(k)).any(|k| desde.is_none_or(|o| self.mecanizado_en(h, k, o).is_none()))
        });
        let bordes = (0..self.n_biseles).any(|i| cam_biblioteca::proceso::CARAS_MECANIZADO.iter().all(|&cara| self.borde_en_cara(i, cara).is_none()));
        fuera || bordes
    }

    /// El redondeo o chaflán `i` visto desde `cara`, si se hace desde ella: en la boca (la
    /// tapa en la cara o en el piso del sketch). Con todos los lados es una vuelta cerrada; con
    /// algunos, el recorrido de esos lados sobre la línea del croquis.
    pub(super) fn borde_en_cara(&self, i: usize, cara: CaraMecanizado) -> Option<Mecanizado> {
        let b = self.biseles[..self.n_biseles].get(i)?;
        let (h, k) = (b.hoja as usize, b.k as usize);
        let elegidos = &b.figuras[..b.n as usize];
        if h == HOJA_BLOQUE {
            let desde_aca = (cara == CaraMecanizado::Arriba && b.tapa == 1) || (cara == CaraMecanizado::Abajo && b.tapa == 0);
            return (desde_aca && !elegidos.is_empty()).then_some(Mecanizado::Borde { medida: b.medida, chaflan: b.chaflan, desde: Q64::CERO, exterior: true });
        }
        let hondo = self.hondo_en_cara(h, cara)?;
        let c = self.croquis_de_hoja(h);
        if k >= c.n_extrusiones as usize || !c.extrusion_valida(k) {
            return None;
        }
        // Tapa 1: la boca. Tapa 0: el fondo (de un corte que no pasa, o alrededor de lo que
        // sobresale): una vuelta a la profundidad del fondo; la forma es la de la fresa.
        let desde = match b.tapa {
            1 => hondo,
            0 if !self.pasante.es(h, k) => (hondo + self.hondo(h, k) - b.medida).max(Q64::CERO),
            _ => return None,
        };
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        let n = extrusion::contorno(c, c.extrusiones[k].semilla, &mut tramos)?;
        if !tramos[..n].iter().any(|t| elegidos.contains(&t.e)) {
            return None;
        }
        let exterior = c.extrusiones[k].tipo == TipoExtrusion::Saliente;
        Some(Mecanizado::Borde { medida: b.medida, chaflan: b.chaflan, desde, exterior })
    }

    /// Los trazos de un borde que se hace desde la cara (la del bloque, en los ejes de la cara).
    fn trazos_borde(&self, b: Bloque, i: usize, nombre: &str, f: &mut dyn FnMut(Trazo, &str)) {
        let bisel = self.biseles[i];
        let (h, k) = (bisel.hoja as usize, bisel.k as usize);
        if h == HOJA_BLOQUE {
            // Abajo: V = −Y, con el cero en la esquina: y' = ancho − y.
            let abajo = self.cara_mec == CaraMecanizado::Abajo;
            let q = |x: Q64, y: Q64| Punto2::new(x, if abajo { b.ancho - y } else { y });
            let r = [q(Q64::CERO, Q64::CERO), q(b.largo, Q64::CERO), q(b.largo, b.ancho), q(Q64::CERO, b.ancho)];
            for l in 0..4 {
                if bisel.figuras[..bisel.n as usize].contains(&(l as u16)) {
                    f(Trazo::Linea { a: r[l], b: r[(l + 1) % 4] }, nombre);
                }
            }
            return;
        }
        let c = self.croquis_de_hoja(h);
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        let Some(n) = extrusion::contorno(c, c.extrusiones[k].semilla, &mut tramos) else { return };
        for t in tramos[..n].iter().filter(|t| bisel.figuras[..bisel.n as usize].contains(&t.e)) {
            c.trazos_de(t.e, |z| f(z, nombre));
        }
    }

    /// Largo y ancho del bloque visto desde la cara que se mecaniza (ejes U y V de la máquina).
    fn medidas_en_cara(&self, b: Bloque) -> (Q64, Q64) {
        let e = Diseno::ejes_cara(self.cara_mec);
        let m = [b.largo, b.ancho, b.espesor];
        let lado = |k: usize| (0..3).fold(Q64::CERO, |s, i| if e[k][i] != Q64::CERO { s + m[i] } else { s });
        (lado(0), lado(1))
    }

    /// Un trazo que se mecaniza sin ser un maquinado: lo grabado y los puntos.
    fn se_mecaniza_suelto(c: &Croquis, t: &Trazo, capa: u8) -> bool {
        matches!(c.capa(capa), "GRABADO" | "AGUJEROS") || matches!(t, Trazo::Punto(_))
    }


    pub(super) fn mecanizado_de(&self, h: usize, k: usize) -> (Mecanizado, bool) {
        let x = self.croquis_de_hoja(h).extrusiones[k];
        match (x.tipo, self.pasante.es(h, k)) {
            (TipoExtrusion::Saliente, true) => (Mecanizado::Exterior, false),
            (TipoExtrusion::Saliente, false) => (Mecanizado::Vaciado(x.distancia.abs()), true),
            (_, true) => (Mecanizado::InteriorPasante, false),
            (_, false) => (Mecanizado::Vaciado(x.distancia.abs()), false),
        }
    }

    /// El plan de la cara que se mecaniza: los maquinados de su sketch y de los sketchs de
    /// sus pisos.
    pub(super) fn plan_trabajo(&self, b: Bloque) -> PlanPieza {
        let e = Diseno::ejes_cara(self.cara_mec);
        let m = [b.largo, b.ancho, b.espesor];
        let alto = (0..3).fold(Q64::CERO, |s, i| if e[2][i] != Q64::CERO { s + m[i] } else { s });
        let mut plan = PlanPieza::vacio(alto);
        for (h, hondo) in self.hojas_de_cara(self.cara_mec) {
            let c = self.croquis_de_hoja(h);
            for k in 0..c.n_extrusiones {
                if c.extrusion_valida(k) {
                    if let Some((m, rebaje)) = self.mecanizado_en(h, k, hondo) {
                        plan.poner_con(Self::nombre_mecanizado(m, rebaje), m, self.herr_para_proceso(h, k));
                    }
                }
            }
        }
        // Lo de las paredes (de costado, con su trama).
        for (h, trama) in self.paredes_de_cara(self.cara_mec) {
            let c = self.croquis_de_hoja(h);
            for k in 0..c.n_extrusiones {
                if c.extrusion_valida(k) {
                    let m = self.mecanizado_pared(h, k);
                    plan.poner_pared(Self::nombre_pared(m, h), m, self.herr_para_proceso(h, k), trama);
                }
            }
        }
        // Los redondeos y chaflanes, después de lo que abre las bocas.
        for i in 0..self.n_biseles {
            if let Some(m) = self.borde_en_cara(i, self.cara_mec) {
                plan.poner(Self::nombre_mecanizado(m, false), m);
            }
        }
        plan
    }

    /// Los trazos de la cara de arriba con la capa de su maquinado (cero = la
    /// esquina del bloque). Un relieve lleva además el borde de afuera,
    /// corrido `aire` para que la fresa limpie las esquinas.
    pub(super) fn trazos_trabajo(&self, b: Bloque, aire: Q64, f: &mut dyn FnMut(Trazo, &str)) {
        let hojas: [Option<(usize, Q64)>; MAX_HOJAS] = {
            let mut v = [None; MAX_HOJAS];
            for (i, x) in self.hojas_de_cara(self.cara_mec).enumerate().take(MAX_HOJAS) {
                v[i] = Some(x);
            }
            v
        };
        for (h, hondo) in hojas.into_iter().flatten() {
            self.trazos_hoja(b, aire, h, hondo, f);
        }
        // Lo de las paredes: en la trama de cada pared (la escritura la pasa a la de la cara).
        let mut paredes = [usize::MAX; MAX_HOJAS];
        for (i, (h, _)) in self.paredes_de_cara(self.cara_mec).enumerate().take(MAX_HOJAS) {
            paredes[i] = h;
        }
        for h in paredes.into_iter().filter(|&h| h != usize::MAX) {
            let c = self.croquis_de_hoja(h);
            let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
            for k in 0..c.n_extrusiones {
                if !c.extrusion_valida(k) {
                    continue;
                }
                let nombre = Self::nombre_pared(self.mecanizado_pared(h, k), h);
                let Some(n) = extrusion::contorno(c, c.extrusiones[k].semilla, &mut tramos) else { continue };
                for t in &tramos[..n] {
                    c.trazos_de(t.e, |z| f(z, nombre.como_str()));
                }
            }
        }
        for i in 0..self.n_biseles {
            if let Some(m) = self.borde_en_cara(i, self.cara_mec) {
                let nombre = Self::nombre_mecanizado(m, false);
                self.trazos_borde(b, i, nombre.como_str(), f);
            }
        }
    }

    /// Los trazos de un sketch de la cara con la capa de su maquinado.
    fn trazos_hoja(&self, b: Bloque, aire: Q64, h: usize, hondo: Q64, f: &mut dyn FnMut(Trazo, &str)) {
        let c = self.croquis_de_hoja(h);
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        let mut usada = [false; MAX_ENTIDADES];
        let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
        let mut pol2 = [Punto2::ORIGEN; MAX_POLIGONO];
        for k in 0..c.n_extrusiones {
            if !c.extrusion_valida(k) {
                continue;
            }
            let Some(n) = extrusion::contorno(c, c.extrusiones[k].semilla, &mut tramos) else { continue };
            for t in &tramos[..n] {
                usada[t.e as usize] = true;
            }
            let Some((m, rebaje)) = self.mecanizado_en(h, k, hondo) else { continue };
            let nombre = Self::nombre_mecanizado(m, rebaje);
            // Uno adentro de otro de su clase ya lo cubre ese (no es una isla).
            let np = extrusion::poligono(c, &tramos[..n], &mut pol);
            let cubierto = np > 0
                && (0..c.n_extrusiones).any(|j| {
                    if j == k || !c.extrusion_valida(j) || !self.misma_clase(h, j, k) {
                        return false;
                    }
                    let nj = poligono_de(c, j, &mut pol2);
                    nj >= 3 && pol[..np].iter().all(|&q| dentro_poligono(&pol2[..nj], q))
                });
            if !cubierto {
                for t in &tramos[..n] {
                    c.trazos_de(t.e, |z| f(z, nombre.como_str()));
                }
            }
            if rebaje && self.primero_de_clase(h, k) == k {
                let (largo, ancho) = self.medidas_en_cara(b);
                let (x0, y0, x1, y1) = (-aire, -aire, largo + aire, ancho + aire);
                let q = [Punto2::new(x0, y0), Punto2::new(x1, y0), Punto2::new(x1, y1), Punto2::new(x0, y1)];
                for i in 0..4 {
                    f(Trazo::Linea { a: q[i], b: q[(i + 1) % 4] }, nombre.como_str());
                }
            }
        }
        // Dibujar no corta: fuera de los maquinados solo se graba y se perfora.
        for e in c.vivos_entidades() {
            let ent = c.entidades[e as usize];
            if !ent.construccion && !usada[e as usize] {
                c.trazos_de(e, |t| {
                    if Self::se_mecaniza_suelto(c, &t, ent.capa) {
                        f(t, c.capa(ent.capa));
                    }
                });
            }
        }
    }

    // ── Árbol ────────────────────────────────────────────────────────

    /// El árbol del trabajo: el material y los sketchs, cada uno con lo suyo debajo.
    pub(super) fn filas_trabajo(&self, b: Bloque, emitir: &mut dyn FnMut(Fila)) {
        let fila = |nivel: i32, icono: Ico, texto: &str, extra: &str, accion: FilaAccion| Fila { nivel, icono, texto: TextoFijo::de(texto), extra: TextoFijo::de(extra), accion };
        emitir(fila(0, ic::PIEZA, self.nombre.como_str(), "", FilaAccion::Nada));
        let mut medidas: TextoFijo<48> = TextoFijo::vacio();
        let _ = write!(medidas, "{}×{}×{}", texto_q(b.largo, 1).como_str(), texto_q(b.ancho, 1).como_str(), texto_q(b.espesor, 1).como_str());
        emitir(fila(1, ic::CUERPO, b.material(), medidas.como_str(), FilaAccion::Material));
        let mut n_sketch = 0;
        for h in PRIMER_SKETCH..self.n_hojas {
            if !self.es_sketch(h) {
                continue;
            }
            n_sketch += 1;
            let mut t: TextoFijo<40> = TextoFijo::vacio();
            let _ = write!(t, "Sketch {}", n_sketch);
            let lugar = self.lugar_sketch(h);
            let editando = h == self.hoja && !self.vista3d;
            emitir(fila(1, ic::CROQUIS_CARA, t.como_str(), if editando { "editando" } else { lugar.como_str() }, FilaAccion::Hoja(h)));
            let c = self.croquis_de_hoja(h);
            for k in 0..c.n_extrusiones {
                if !c.extrusiones[k].viva {
                    continue;
                }
                let icono = if c.extrusiones[k].tipo == TipoExtrusion::Corte { ic::CORTAR } else { ic::ALREDEDOR };
                let nombre = self.nombre_maquinado(h, k);
                if !c.extrusion_valida(k) {
                    emitir(fila(2, icono, nombre.como_str(), "contorno abierto", FilaAccion::Extrusion(h, k)));
                    continue;
                }
                if self.primero_de_clase(h, k) != k {
                    continue;
                }
                let n = (k..c.n_extrusiones).filter(|&j| c.extrusiones[j].viva && self.misma_clase(h, j, k) && c.extrusion_valida(j)).count();
                let mut e: TextoFijo<24> = TextoFijo::vacio();
                if n > 1 {
                    let _ = write!(e, "×{}", n);
                }
                emitir(fila(2, icono, nombre.como_str(), e.como_str(), FilaAccion::Extrusion(h, k)));
                // Debajo, con qué herramienta se hace (2,5D).
                if self.sketch_con_herramientas(h) {
                    emitir(fila(3, ic::HERRAMIENTAS, self.etiqueta_herr(h, k).como_str(), "", FilaAccion::Extrusion(h, k)));
                }
            }
            for i in 0..self.n_biseles {
                if self.biseles[i].hoja as usize == h {
                    self.emitir_bisel(i, 2, emitir);
                }
            }
        }
        // Los de las aristas del propio material.
        for i in 0..self.n_biseles {
            if self.biseles[i].hoja as usize == HOJA_BLOQUE {
                self.emitir_bisel(i, 1, emitir);
            }
        }
        if n_sketch == 0 {
            emitir(fila(1, ic::CROQUIS, "Nuevo sketch…", "", FilaAccion::NuevoSketch));
        }
    }

    fn emitir_bisel(&self, i: usize, nivel: i32, emitir: &mut dyn FnMut(Fila)) {
        let (t, e) = self.nombre_bisel(i);
        let icono = if self.biseles[i].chaflan { ic::CHAFLAN } else { ic::EMPALME };
        emitir(Fila { nivel, icono, texto: TextoFijo::de(t.como_str()), extra: TextoFijo::de(e.como_str()), accion: FilaAccion::Bisel(i) });
    }
}
