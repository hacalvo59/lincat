//! Gestor de trayectorias.
//!
//! Un **grupo de máquina** (Fresadora o Router) con sus propiedades (archivos,
//! herramientas, stock), sus **grupos de trayectorias** y sus **operaciones**.
//! Cada operación es un objeto completo: su geometría (de dónde sale), su
//! herramienta, sus alturas de enlace, sus parámetros y un comentario.
//!
//! - **Asociativa:** las operaciones con origen en un maquinado del trabajo o en
//!   una capa del dibujo se crean y se actualizan solas (`sincronizar`). Si el
//!   origen desaparece, la operación queda huérfana y a la vista: no se borra
//!   callada.
//! - **Sucia sin banderas a mano:** cada operación guarda la huella de todo lo
//!   que usó al generarse; si la de hoy no coincide, está sucia. Nunca sale un
//!   G-code viejo.
//! - Sin alloc: arreglos fijos con su máximo, y al llegar al tope se dice.

use crate::config::TextoFijo;
use crate::diseno::{Fnv, FuenteMaquinado, Mecanizado};
use core::fmt::Write;
use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::contorno::{Elemento, Figura};
use cam_biblioteca::generador::Sentido;
use cam_biblioteca::herramienta::CorteLateral;
use cam_biblioteca::lista::ListaFija;
use cam_biblioteca::nombre::Nombre;
use cam_biblioteca::sujecion::{Sujecion, TipoSujecion};
use cam_biblioteca::proceso::{
    nombre_tipo, puentes_de, CaraMecanizado, EnlaceOp, Material, Operacion, Origen, ParamContorno, Perforado, Proceso, Profundidad, PuntoCapa, Refrigerante, Setup, TipoOperacion, CARAS_MECANIZADO, CICLOS, MAX_OPERACIONES, ORDENES, TIPOS_OPERACION,
};
use motor::q64::Q64;

/// Grupos de trayectorias de un grupo de máquina.
pub const MAX_GRUPOS: usize = 16;
/// Operaciones (las que admite el generador).
pub const MAX_OPS: usize = MAX_OPERACIONES;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoMaquina {
    Fresadora,
    Router,
}

impl TipoMaquina {
    pub const fn nombre(self) -> &'static str {
        match self {
            TipoMaquina::Fresadora => "Fresadora",
            TipoMaquina::Router => "Router",
        }
    }
    const fn clave(self) -> &'static str {
        match self {
            TipoMaquina::Fresadora => "fresadora",
            TipoMaquina::Router => "router",
        }
    }
}

/// De dónde salen los avances (Propiedades → Herramientas).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CalculoAvance {
    DeLaHerramienta,
    DelMaterial,
    PorDefecto,
    AMano,
}

impl CalculoAvance {
    const fn clave(self) -> &'static str {
        match self {
            CalculoAvance::DeLaHerramienta => "herramienta",
            CalculoAvance::DelMaterial => "material",
            CalculoAvance::PorDefecto => "defecto",
            CalculoAvance::AMano => "mano",
        }
    }
    fn de_clave(t: &str) -> Option<Self> {
        [CalculoAvance::DeLaHerramienta, CalculoAvance::DelMaterial, CalculoAvance::PorDefecto, CalculoAvance::AMano].into_iter().find(|c| c.clave() == t)
    }
}

/// Propiedades → Archivos.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Archivos {
    /// Nombre del programa NC (vacío = el del trabajo).
    pub nombre_nc: TextoFijo<64>,
    pub extension: TextoFijo<8>,
    /// Post (vacío = el genérico).
    pub post: TextoFijo<32>,
    /// Perforados como ciclos fijos (G81, G83…); si no, expandidos en G0/G1.
    /// De fábrica: sí en la fresadora, no en el router (muchos controles de
    /// router no los aceptan).
    pub ciclos_fijos: bool,
}

/// Propiedades → Herramientas.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct AjustesHerramientas {
    pub avance: CalculoAvance,
    /// Numerar las herramientas en orden (1, 2, 3…) al agregarlas.
    pub secuencial: bool,
    /// Avisar si dos herramientas distintas tienen el mismo número.
    pub avisar_repetidas: bool,
    pub programa: u32,
    pub secuencia_inicio: u32,
    pub secuencia_paso: u32,
}

/// Cómo se mide una altura de enlace.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ModoAltura {
    /// Z del cero de pieza.
    Absoluto,
    /// Desde el tope (la profundidad: cuánto baja desde el tope).
    Incremental,
    /// De donde corresponde: el tope de la cara, el retiro del Z seguro del
    /// stock, la profundidad del maquinado.
    Asociativo,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Altura {
    pub valor: Q64,
    pub modo: ModoAltura,
}

impl Altura {
    const fn absoluta(v: Q64) -> Self {
        Altura { valor: v, modo: ModoAltura::Absoluto }
    }

    /// La altura absoluta, medida desde `tope`; asociativa = `asociada`.
    fn resolver(&self, tope: Q64, asociada: Q64) -> Q64 {
        match self.modo {
            ModoAltura::Absoluto => self.valor,
            ModoAltura::Incremental => tope + self.valor,
            ModoAltura::Asociativo => asociada,
        }
    }
}

/// Parámetros de enlace (Linking Parameters), como los muestra el diálogo;
/// `GrupoMaquina::enlace_absoluto` los pasa a alturas absolutas para el generador.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Enlace {
    /// Solo al principio y al final de la operación (opcional).
    pub despeje: Option<Altura>,
    pub retiro: Altura,
    pub plano_avance: Altura,
    pub tope: Altura,
    pub profundidad: Altura,
}

impl Enlace {
    /// Retiro al Z seguro del stock, plano de avance a 1 mm sobre
    /// el tope, tope en la cara, profundidad del maquinado.
    pub const fn de_fabrica(_z_seguro: Q64) -> Self {
        Enlace {
            despeje: None,
            retiro: Altura { valor: Q64::CERO, modo: ModoAltura::Asociativo },
            plano_avance: Altura { valor: Q64::UNO, modo: ModoAltura::Incremental },
            tope: Altura::absoluta(Q64::CERO),
            profundidad: Altura { valor: Q64::CERO, modo: ModoAltura::Asociativo },
        }
    }
}

/// De dónde sale una operación.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OrigenOp {
    /// Una clase de maquinados del trabajo (sketch y primer maquinado).
    Maquinado { hoja: u8, k: u16 },
    /// Una capa del dibujo (DXF importado, grabados y puntos sueltos).
    Capa(Nombre),
    /// Agregada a mano.
    Manual,
}

/// Una operación del gestor.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct OperacionCam {
    pub grupo: u8,
    /// Tipo, capa, herramienta, profundidad, sentido, activa, puentes…
    pub op: Operacion,
    pub origen: OrigenOp,
    pub enlace: Enlace,
    pub comentario: TextoFijo<48>,
    /// Su trayectoria se ve en la pantalla (Alt+T).
    pub visible: bool,
    /// No se regenera ni se edita.
    pub bloqueada: bool,
    /// El origen ya no existe.
    pub huerfana: bool,
    /// Huella de lo que usó al generarse (0 = nunca se generó).
    pub firma: u64,
    /// Perforado: de qué operación salen los agujeros y cuáles (elegidos a mano).
    pub agujeros: Agujeros,
    /// El tipo lo eligió el usuario (fresado circular en vez de perforado, por
    /// ejemplo): la sincronización no lo cambia ni le cambia la herramienta.
    pub tipo_manual: bool,
}

/// Agujeros elegidos a mano, como mucho, por operación.
pub const MAX_ELEGIDOS: usize = 128;

/// Qué agujeros perfora una operación.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Agujeros {
    /// Los de otra operación (la primera con ese origen), en vez de los propios.
    /// Asociativo: si cambian los de aquella, cambian los de esta.
    pub de: Option<OrigenOp>,
    /// Huellas de posición (`huella_punto`) de los elegidos, en el orden en que se
    /// perforan. Con `n` = 0, todos los de la geometría.
    pub elegidos: [u32; MAX_ELEGIDOS],
    pub n: u8,
}

impl Agujeros {
    /// Todos los de su geometría.
    pub const TODOS: Agujeros = Agujeros { de: None, elegidos: [0; MAX_ELEGIDOS], n: 0 };

    pub fn elegidos(&self) -> &[u32] {
        &self.elegidos[..self.n as usize]
    }

    /// Suma el agujero al final o, si ya estaba, lo saca. `false` si no hay lugar.
    pub fn alternar(&mut self, h: u32) -> bool {
        let n = self.n as usize;
        if let Some(k) = self.elegidos[..n].iter().position(|&x| x == h) {
            self.elegidos.copy_within(k + 1..n, k);
            self.n -= 1;
            self.elegidos[self.n as usize] = 0;
            return true;
        }
        if n == MAX_ELEGIDOS {
            return false;
        }
        self.elegidos[n] = h;
        self.n += 1;
        true
    }
}

/// Huella de la posición de un agujero (al micrón): lo identifica aunque el
/// dibujo se vuelva a armar.
pub fn huella_punto(p: motor::q64::Punto2) -> u32 {
    let mut h = Fnv::nuevo();
    h.u64((p.x * Q64::de_entero(1000)).redondear() as u64);
    h.u64((p.y * Q64::de_entero(1000)).redondear() as u64);
    (h.0 ^ (h.0 >> 32)) as u32
}

/// ¿La operación trabaja sobre agujeros (y se le pueden elegir a mano)? El perforado, el
/// fresado circular, el mandrinado helicoidal y el fresado de rosca.
pub fn de_agujeros(t: TipoOperacion) -> bool {
    matches!(t, TipoOperacion::Perforado | TipoOperacion::FresadoCircular | TipoOperacion::MandrinadoHelicoidal | TipoOperacion::FresadoRosca)
}

/// Los agujeros de una capa, en el orden en que los perfora el generador: los
/// centros de sus círculos y después sus puntos sueltos.
pub fn agujeros_de_capa(elementos: &[Elemento], puntos: &[PuntoCapa], capa: &Nombre, mut f: impl FnMut(motor::q64::Punto2)) {
    let igual = |c: &Nombre| capa.esta_en_blanco() || c.como_str().eq_ignore_ascii_case(capa.como_str());
    for e in elementos.iter().filter(|e| igual(&e.capa) && e.figura.es_circulo()) {
        if let Figura::Arco { c, .. } = e.figura {
            f(c);
        }
    }
    for p in puntos.iter().filter(|p| igual(&p.capa)) {
        f(p.p);
    }
}

/// Lo que da origen a una operación, ya listo para el gestor.
#[derive(Copy, Clone, Debug)]
pub struct Fuente {
    pub origen: OrigenOp,
    /// La operación que se propone si no existe (tipo, herramienta, profundidad…).
    pub propuesta: Operacion,
    /// Si la herramienta la eligió el usuario en el maquinado (manda sobre la operación).
    pub herramienta_elegida: bool,
    pub nombre: TextoFijo<48>,
}

/// Un grupo de máquina con todo lo suyo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct GrupoMaquina {
    /// La clase de la máquina (la que decide lo de fábrica del programa: los ciclos fijos).
    pub maquina: TipoMaquina,
    /// El nombre de su ficha en las máquinas del taller (`maquinas.conf`); de fábrica, el de
    /// la clase («Fresadora», «Router»).
    pub nombre_maquina: TextoFijo<32>,
    pub archivos: Archivos,
    pub herramientas: AjustesHerramientas,
    /// Propiedades → Stock: origen, cara, Z seguro, sobrepasada (las medidas
    /// las da el material del trabajo).
    pub stock: Setup,
    grupos: [TextoFijo<32>; MAX_GRUPOS],
    n_grupos: usize,
    ops: [OperacionCam; MAX_OPS],
    n_ops: usize,
    /// Dónde entra la próxima operación (índice en `ops`; `n_ops` = al final).
    pub insercion: usize,
    /// El grupo donde entra la próxima (si se eligió uno nuevo y vacío).
    grupo_insercion: Option<u8>,
    /// Orígenes cuyas operaciones el usuario borró: sincronizar no las vuelve a crear.
    excluidos: [OrigenOp; MAX_OPS],
    n_excluidos: usize,
}

/// Por qué no se pudo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorGestor {
    DemasiadasOperaciones,
    DemasiadosGrupos,
}

impl core::fmt::Display for ErrorGestor {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self {
            ErrorGestor::DemasiadasOperaciones => write!(f, "el gestor admite {MAX_OPS} operaciones"),
            ErrorGestor::DemasiadosGrupos => write!(f, "el gestor admite {MAX_GRUPOS} grupos de trayectorias"),
        }
    }
}

pub const OP_VACIA: OperacionCam = OperacionCam {
    grupo: 0,
    op: Operacion {
        nombre: Nombre::VACIO,
        tipo: TipoOperacion::Grabado,
        capa: Nombre::VACIO,
        herramienta: 1,
        profundidad: Profundidad::Pasante,
        sentido: Sentido::Concordante,
        activa: true,
        paso_lateral: Q64::CERO,
        sobremetal: Q64::CERO,
        puentes: 0,
        enlace: EnlaceOp::DEL_SETUP,
        refrigerante: Refrigerante::DelMaterial,
        perforado: Perforado::DE_FABRICA,
        contorno: ParamContorno::DE_FABRICA,
        cajera: cam_biblioteca::proceso::ParamCajera::DE_FABRICA,
        planeado: cam_biblioteca::proceso::ParamPlaneado::DE_FABRICA,
        agujeros: cam_biblioteca::agujeros::ParamAgujeros::DE_FABRICA,
        grabado_ancho: Q64::CERO,
        relieve: cam_biblioteca::proceso::RelieveOp::DE_FABRICA,
        trama: None,
        texto_antes: cam_biblioteca::proceso::TextoPrograma::VACIO,
        texto_despues: cam_biblioteca::proceso::TextoPrograma::VACIO,
        referencia: cam_biblioteca::proceso::Referencia::NINGUNA,
    },
    origen: OrigenOp::Manual,
    enlace: Enlace::de_fabrica(Q64::CERO),
    comentario: TextoFijo::vacio(),
    visible: true,
    bloqueada: false,
    huerfana: false,
    firma: 0,
    agujeros: Agujeros::TODOS,
    tipo_manual: false,
};

impl GrupoMaquina {
    /// Máquina → Fresadora (o Router): el grupo con un grupo de trayectorias vacío.
    pub fn nuevo(maquina: TipoMaquina, stock: Setup) -> Self {
        let mut g = GrupoMaquina {
            maquina,
            nombre_maquina: TextoFijo::de(maquina.nombre()),
            archivos: Archivos { nombre_nc: TextoFijo::vacio(), extension: TextoFijo::de("nc"), post: TextoFijo::vacio(), ciclos_fijos: maquina == TipoMaquina::Fresadora },
            herramientas: AjustesHerramientas { avance: CalculoAvance::DeLaHerramienta, secuencial: true, avisar_repetidas: true, programa: 1000, secuencia_inicio: 10, secuencia_paso: 10 },
            stock,
            grupos: [TextoFijo::vacio(); MAX_GRUPOS],
            n_grupos: 1,
            ops: [OP_VACIA; MAX_OPS],
            n_ops: 0,
            insercion: 0,
            grupo_insercion: None,
            excluidos: [OrigenOp::Manual; MAX_OPS],
            n_excluidos: 0,
        };
        g.grupos[0] = TextoFijo::de("Grupo de trayectorias-1");
        g
    }

    pub fn grupos(&self) -> &[TextoFijo<32>] {
        &self.grupos[..self.n_grupos]
    }

    /// Cambia el nombre del grupo de trayectorias `k`. `false` si el nombre queda
    /// vacío, no entra (32 bytes) o tiene saltos de línea (el archivo es por líneas).
    pub fn renombrar_grupo(&mut self, k: usize, nombre: &str) -> bool {
        let n = nombre.trim();
        if k >= self.n_grupos || n.is_empty() || n.len() > 32 || n.chars().any(char::is_control) {
            return false;
        }
        self.grupos[k] = TextoFijo::de(n);
        true
    }

    pub fn ops(&self) -> &[OperacionCam] {
        &self.ops[..self.n_ops]
    }

    pub fn op_mut(&mut self, i: usize) -> Option<&mut OperacionCam> {
        self.ops[..self.n_ops].get_mut(i)
    }

    /// Grupo de trayectorias nuevo al final. Devuelve su índice.
    pub fn nuevo_grupo(&mut self, nombre: &str) -> Result<usize, ErrorGestor> {
        if self.n_grupos == MAX_GRUPOS {
            return Err(ErrorGestor::DemasiadosGrupos);
        }
        self.grupos[self.n_grupos] = TextoFijo::de(nombre);
        self.n_grupos += 1;
        Ok(self.n_grupos - 1)
    }

    /// Agrega un planeado de la cara de arriba (0,5 mm, con la fresa plana más grande),
    /// al principio de su grupo: se planea antes de todo. Devuelve dónde quedó.
    pub fn agregar_planeado(&mut self, biblioteca: &Biblioteca) -> Result<usize, ErrorGestor> {
        use cam_biblioteca::herramienta::TipoPunta;
        let t = biblioteca
            .iter()
            .filter(|f| f.herramienta.corte_lateral == CorteLateral::Si && matches!(f.herramienta.tipo_punta, TipoPunta::Plana))
            .max_by_key(|f| f.herramienta.diametro.0)
            .map_or(1, |f| f.numero_t);
        let mut op = Operacion::nueva(TipoOperacion::Planeado, Nombre::VACIO, t);
        op.profundidad = Profundidad::Fija(Q64::de_fraccion(1, 2));
        let grupo = self.grupo_de_insercion();
        let mut enlace = Enlace::de_fabrica(self.stock.z_seguro);
        if self.stock.sobreespesor > Q64::CERO {
            // Con sobreespesor: desde arriba del material hasta la cara de la pieza (z = 0),
            // las dos alturas atadas al stock (siguen al sobreespesor si cambia).
            enlace.tope = Altura { valor: Q64::CERO, modo: ModoAltura::Asociativo };
        }
        let nueva = OperacionCam { grupo, op, origen: OrigenOp::Manual, enlace, comentario: TextoFijo::de("Planeado de la cara"), ..OP_VACIA };
        let i = (0..self.n_ops).find(|&j| self.ops[j].grupo == grupo).unwrap_or(self.n_ops.min(self.insercion));
        let al_final = self.insercion == self.n_ops;
        self.insertar(i, nueva)?;
        if al_final {
            self.insercion = self.n_ops;
        }
        Ok(i)
    }

    /// El grupo donde entran las operaciones nuevas (el de la operación junto a
    /// la flecha de inserción; si no hay ninguna, el último).
    fn grupo_de_insercion(&self) -> u8 {
        if let Some(k) = self.grupo_insercion {
            return k;
        }
        if self.insercion > 0 && self.insercion <= self.n_ops {
            self.ops[self.insercion - 1].grupo
        } else if self.n_ops > 0 {
            self.ops[0].grupo
        } else {
            (self.n_grupos - 1) as u8
        }
    }

    fn insertar(&mut self, i: usize, op: OperacionCam) -> Result<(), ErrorGestor> {
        if self.n_ops == MAX_OPS {
            return Err(ErrorGestor::DemasiadasOperaciones);
        }
        let i = i.min(self.n_ops);
        self.ops.copy_within(i..self.n_ops, i + 1);
        self.ops[i] = op;
        self.n_ops += 1;
        if self.insercion >= i {
            self.insercion += 1;
        }
        Ok(())
    }

    /// Pone al día las operaciones con las fuentes de hoy (maquinados y capas):
    /// crea las que faltan, actualiza lo asociativo de las que están y marca
    /// huérfanas las que perdieron su origen. Lo que el usuario cambió a mano
    /// (sentido, puentes, comentario, enlace…) se respeta.
    pub fn sincronizar(&mut self, fuentes: &[Fuente], biblioteca: &Biblioteca) -> Result<(), ErrorGestor> {
        for o in &mut self.ops[..self.n_ops] {
            if o.origen != OrigenOp::Manual {
                o.huerfana = !fuentes.iter().any(|f| f.origen == o.origen);
            }
        }
        for f in fuentes {
            if self.excluidos[..self.n_excluidos].contains(&f.origen) {
                continue;
            }
            let mut existe = false;
            for o in self.ops[..self.n_ops].iter_mut().filter(|o| o.origen == f.origen) {
                existe = true;
                if o.bloqueada {
                    continue;
                }
                // Lo asociativo: de dónde salen los trazos, qué es y a qué profundidad.
                o.op.capa = f.propuesta.capa;
                if !o.tipo_manual && (o.op.tipo != f.propuesta.tipo || !herramienta_sirve(biblioteca, o.op.herramienta, f.propuesta.tipo)) {
                    o.op.tipo = f.propuesta.tipo;
                    o.op.nombre = f.propuesta.nombre;
                    o.op.herramienta = f.propuesta.herramienta;
                    o.op.puentes = f.propuesta.puentes;
                }
                o.op.profundidad = f.propuesta.profundidad;
                if f.herramienta_elegida && !o.tipo_manual {
                    o.op.herramienta = f.propuesta.herramienta;
                }
            }
            if existe {
                continue;
            }
            // Nueva: en la flecha de inserción si el usuario la movió; si está
            // al final, en el orden recomendado (lo que no suelta la pieza
            // primero, el contorno exterior al final).
            let grupo = self.grupo_de_insercion();
            let nueva = OperacionCam {
                grupo,
                op: f.propuesta,
                origen: f.origen,
                enlace: Enlace::de_fabrica(self.stock.z_seguro),
                comentario: f.nombre,
                visible: true,
                bloqueada: false,
                huerfana: false,
                firma: 0,
                agujeros: Agujeros::TODOS,
                tipo_manual: false,
            };
            let i = if self.insercion == self.n_ops {
                let clave = cam_biblioteca::proceso::orden_recomendado;
                (0..self.n_ops).find(|&j| clave(self.ops[j].op.tipo) > clave(nueva.op.tipo)).unwrap_or(self.n_ops)
            } else {
                self.insercion
            };
            let al_final = self.insercion == self.n_ops;
            self.insertar(i, nueva)?;
            if al_final {
                self.insercion = self.n_ops;
            }
        }
        // Los agujeros de otra operación: si aquella ya no está, esta queda sin origen.
        for i in 0..self.n_ops {
            if let Some(de) = self.ops[i].agujeros.de {
                let falta = !self.ops[..self.n_ops].iter().any(|x| x.origen == de && x.agujeros.de.is_none());
                if falta || self.ops[i].origen == OrigenOp::Manual {
                    self.ops[i].huerfana = falta;
                }
            }
        }
        Ok(())
    }

    /// La capa y los agujeros elegidos que usa de verdad una operación: los
    /// propios o los de la operación de la que toma los agujeros.
    pub fn agujeros_de<'a>(&'a self, o: &'a OperacionCam) -> (Nombre, &'a [u32]) {
        if let Some(de) = o.agujeros.de {
            if let Some(x) = self.ops[..self.n_ops].iter().find(|x| x.origen == de && x.agujeros.de.is_none()) {
                return (x.op.capa, x.agujeros.elegidos());
            }
        }
        (o.op.capa, o.agujeros.elegidos())
    }

    /// Sube (`d` = −1) o baja (`d` = +1) la operación `i`. Al pasar el borde de
    /// su grupo entra al vecino. Devuelve dónde quedó.
    pub fn mover(&mut self, i: usize, d: isize) -> Option<usize> {
        if i >= self.n_ops {
            return None;
        }
        let j = i as isize + d;
        if j < 0 || j as usize >= self.n_ops {
            return None;
        }
        let j = j as usize;
        if self.ops[j].grupo != self.ops[i].grupo {
            // Primero cambia de grupo, sin moverse de lugar.
            self.ops[i].grupo = self.ops[j].grupo;
            return Some(i);
        }
        self.ops.swap(i, j);
        Some(j)
    }

    /// Los cambios de herramienta del programa: las operaciones que entran (activas y con
    /// origen), en orden, cada vez que la herramienta no es la de la anterior.
    pub fn cambios_de_herramienta(&self) -> u32 {
        let mut anterior = None;
        let mut n = 0;
        for o in self.ops[..self.n_ops].iter().filter(|o| o.op.activa && !o.huerfana) {
            if anterior != Some(o.op.herramienta) {
                n += 1;
                anterior = Some(o.op.herramienta);
            }
        }
        n
    }

    /// ¿La operación `j` (antes) tiene que seguir antes que la `k`? Lo que el orden por
    /// herramienta no cambia nunca:
    /// - la misma capa (broca → avellanador → escariador; desbaste → acabado); sin capa son
    ///   todas;
    /// - el planeado deja la cara: lo de después no pasa adelante;
    /// - el contorno de afuera y la sierra sueltan la pieza: no pasan adelante de nada;
    /// - el remecanizado corta lo que dejaron las de antes;
    /// - los agujeros de otra operación van después de aquella.
    fn va_antes(&self, j: usize, k: usize) -> bool {
        let (a, b) = (&self.ops[j], &self.ops[k]);
        let (ca, cb) = (self.agujeros_de(a).0, self.agujeros_de(b).0);
        let misma = ca.esta_en_blanco() || cb.esta_en_blanco() || ca.como_str().eq_ignore_ascii_case(cb.como_str());
        misma
            || a.op.tipo == TipoOperacion::Planeado
            || matches!(b.op.tipo, TipoOperacion::ContornoExterior | TipoOperacion::Sierra)
            || (b.op.tipo == TipoOperacion::Vaciado && b.op.cajera.opciones.remecanizar > Q64::CERO)
            || b.agujeros.de.is_some_and(|d| d == a.origen)
    }

    /// Ordena cada grupo de trayectorias por herramienta, para cambiar menos: sigue con la
    /// herramienta que está puesta mientras alguna operación suya pueda pasar adelante (ver
    /// [`Self::va_antes`]); si no, la primera que queda. Lo demás queda en el orden del usuario.
    /// Devuelve los cambios de herramienta de antes y de después.
    pub fn ordenar_por_herramienta(&mut self) -> (u32, u32) {
        let antes = self.cambios_de_herramienta();
        let mut inicio = 0;
        while inicio < self.n_ops {
            let grupo = self.ops[inicio].grupo;
            let mut fin = inicio;
            while fin < self.n_ops && self.ops[fin].grupo == grupo {
                fin += 1;
            }
            self.ordenar_tramo(inicio, fin);
            inicio = fin;
        }
        (antes, self.cambios_de_herramienta())
    }

    /// El orden por herramienta de las operaciones `inicio..fin` (un grupo), en el lugar: la
    /// elegida en cada paso sube hasta su puesto y las que salta bajan uno, sin cambiar su orden.
    fn ordenar_tramo(&mut self, inicio: usize, fin: usize) {
        let mut puesta: Option<u32> = None;
        for n in inicio..fin {
            // Las que quedan son n..fin, en el orden del usuario.
            let libre = |k: usize| (n..k).all(|j| !self.va_antes(j, k));
            // La que sigue con la herramienta puesta (solo cuentan las que entran al programa).
            let k = puesta.and_then(|t| (n..fin).find(|&k| self.ops[k].op.activa && !self.ops[k].huerfana && self.ops[k].op.herramienta == t && libre(k))).unwrap_or(n);
            self.ops[n..=k].rotate_right(1);
            if self.ops[n].op.activa && !self.ops[n].huerfana {
                puesta = Some(self.ops[n].op.herramienta);
            }
        }
    }

    /// Copia la operación `i` justo después (la copia es manual: no la toca
    /// la sincronización, salvo su geometría si tenía origen).
    pub fn copiar_despues(&mut self, i: usize) -> Result<usize, ErrorGestor> {
        let mut c = *self.ops.get(i).filter(|_| i < self.n_ops).ok_or(ErrorGestor::DemasiadasOperaciones)?;
        c.firma = 0;
        self.insertar(i + 1, c)?;
        Ok(i + 1)
    }

    /// Borra las operaciones marcadas en `elegidas` (bit i = operación i). Las
    /// de un maquinado o una capa no se vuelven a crear solas.
    pub fn borrar(&mut self, elegidas: u32) {
        let mut i = 0;
        let mut k = 0;
        while i < self.n_ops {
            if elegidas >> k & 1 == 1 {
                let o = self.ops[i].origen;
                let quedan_otras = self.ops[..self.n_ops].iter().enumerate().any(|(j, x)| j != i && x.origen == o && elegidas >> (k + j - i) & 1 == 0);
                if o != OrigenOp::Manual && !quedan_otras && !self.excluidos[..self.n_excluidos].contains(&o) && self.n_excluidos < MAX_OPS {
                    self.excluidos[self.n_excluidos] = o;
                    self.n_excluidos += 1;
                }
                self.ops.copy_within(i + 1..self.n_ops, i);
                self.n_ops -= 1;
                // La casilla que queda libre, vacía (nada viejo dando vueltas).
                self.ops[self.n_ops] = OP_VACIA;
                if self.insercion > i {
                    self.insercion -= 1;
                }
            } else {
                i += 1;
            }
            k += 1;
        }
    }

    /// Vuelve a dejar que la sincronización cree las operaciones borradas.
    pub fn restaurar_borradas(&mut self) {
        self.n_excluidos = 0;
    }

    /// Muestra u oculta las trayectorias de las elegidas (Alt+T): si alguna se
    /// ve, se ocultan todas; si no, se muestran.
    pub fn alternar_visibles(&mut self, elegidas: u32) {
        let alguna = (0..self.n_ops).any(|i| elegidas >> i & 1 == 1 && self.ops[i].visible);
        for i in 0..self.n_ops {
            if elegidas >> i & 1 == 1 {
                self.ops[i].visible = !alguna;
            }
        }
    }

    /// Activa o desactiva (entra o no al programa) las elegidas: si alguna está
    /// activa, se desactivan todas; si no, se activan.
    pub fn alternar_activas(&mut self, elegidas: u32) {
        let alguna = (0..self.n_ops).any(|i| elegidas >> i & 1 == 1 && self.ops[i].op.activa);
        for i in 0..self.n_ops {
            if elegidas >> i & 1 == 1 && !self.ops[i].bloqueada {
                self.ops[i].op.activa = !alguna;
            }
        }
    }

    /// Bloquea o desbloquea las elegidas (una bloqueada no la toca la sincronización).
    pub fn alternar_bloqueadas(&mut self, elegidas: u32) {
        let alguna = (0..self.n_ops).any(|i| elegidas >> i & 1 == 1 && self.ops[i].bloqueada);
        for i in 0..self.n_ops {
            if elegidas >> i & 1 == 1 {
                self.ops[i].bloqueada = !alguna;
            }
        }
    }

    /// Pone la flecha de inserción en `i` (0..=cantidad de operaciones).
    pub fn mover_flecha(&mut self, i: usize) {
        self.insercion = i.min(self.n_ops);
        self.grupo_insercion = None;
    }

    /// Grupo de trayectorias nuevo («Grupo de trayectorias-N»); la flecha de
    /// inserción pasa a él (al final), así lo próximo entra ahí.
    pub fn grupo_nuevo_al_final(&mut self) -> Result<usize, ErrorGestor> {
        let mut nombre: TextoFijo<32> = TextoFijo::vacio();
        let _ = write!(nombre, "Grupo de trayectorias-{}", self.n_grupos + 1);
        let k = self.nuevo_grupo(nombre.como_str())?;
        self.insercion = self.n_ops;
        self.grupo_insercion = Some(k as u8);
        Ok(k)
    }

    /// La huella de todo lo que la operación `i` usa hoy: la geometría de su
    /// capa (`geometria`), sus parámetros, su enlace y el stock.
    pub fn huella(&self, i: usize, geometria: u64, material: &Material) -> u64 {
        let o = &self.ops[i];
        let mut h = Fnv::nuevo();
        h.u64(geometria);
        h.u64(TIPOS_OPERACION.iter().position(|t| *t == o.op.tipo).unwrap_or(9) as u64);
        h.u64(o.op.herramienta as u64);
        match o.op.profundidad {
            Profundidad::Pasante => h.u64(u64::MAX),
            Profundidad::Fija(d) => h.q64(d),
        }
        h.u64((o.op.sentido == Sentido::Concordante) as u64 | (o.op.activa as u64) << 1 | (o.op.puentes as u64) << 8);
        h.q64(o.op.paso_lateral);
        h.q64(o.op.sobremetal);
        h.u64(o.op.refrigerante as u64);
        // El relieve, solo en su tipo (así las huellas de antes siguen valiendo).
        if o.op.tipo == TipoOperacion::Relieve {
            h.u64(0x7265_6c69_6576_65 ^ (o.op.relieve.acabado as u64) ^ (o.op.relieve.en_y as u64) << 1 ^ (o.op.relieve.tensor as u64) << 2);
        }
        // El texto en el programa, solo si hay (así las huellas de antes siguen valiendo).
        if !o.op.texto_antes.esta_en_blanco() || !o.op.texto_despues.esta_en_blanco() {
            h.bytes(o.op.texto_antes.como_str().trim().as_bytes());
            h.bytes(o.op.texto_despues.como_str().trim().as_bytes());
        }
        // Los puntos de referencia, solo si hay.
        if o.op.referencia != cam_biblioteca::proceso::Referencia::NINGUNA {
            for r in [o.op.referencia.entrada, o.op.referencia.salida] {
                match r {
                    Some(q) => {
                        h.q64(q.x);
                        h.q64(q.y);
                    }
                    None => h.u64(u64::MAX),
                }
            }
        }
        for a in [Some(o.enlace.retiro), Some(o.enlace.plano_avance), Some(o.enlace.tope), Some(o.enlace.profundidad), o.enlace.despeje] {
            match a {
                Some(a) => {
                    h.q64(a.valor);
                    h.u64(a.modo as u64);
                }
                None => h.u64(u64::MAX),
            }
        }
        for v in [material.largo, material.ancho, material.espesor, self.stock.z_seguro, self.stock.sobrepasada] {
            h.q64(v);
        }
        h.u64((self.stock.origen == Origen::Centro) as u64);
        h.u64(CARAS_MECANIZADO.iter().position(|c| *c == self.stock.cara).unwrap_or(0) as u64);
        // El origen de trabajo, solo si no es G54 (así las huellas de antes siguen valiendo).
        if self.stock.origen_trabajo != 1 {
            h.u64(0x6f72_6967_656e | (self.stock.origen_trabajo as u64) << 56);
        }
        // El sobreespesor de arriba, solo si lo hay (ídem).
        if self.stock.sobreespesor != Q64::CERO {
            h.u64(0x736f_6272_65);
            h.q64(self.stock.sobreespesor);
        }
        // La sujeción, solo si la hay (ídem): sube los retiros.
        let su = self.stock.sujecion;
        if su.tipo != TipoSujecion::Ninguna {
            h.u64(0x7375_6a65 | (su.tipo as u64) << 40 | (su.cantidad as u64) << 48);
            for v in [su.alto, su.largo, su.ancho, su.entra] {
                h.q64(v);
            }
        }
        // Lo del contorno solo si no es lo de fábrica (las demás conservan su huella).
        if o.op.contorno != ParamContorno::DE_FABRICA {
            let c = &o.op.contorno;
            for v in [c.sobremetal_pared, c.sobremetal_piso, c.separacion_desbaste, c.separacion_acabado, c.paso_z, c.paso_z_acabado] {
                h.q64(v);
            }
            h.u64(c.pasadas_desbaste as u64 | (c.pasadas_acabado as u64) << 8 | (c.pasadas_z_acabado as u64) << 16 | (c.acabado_solo_al_fondo as u64) << 24);
            let es = &c.entrada_salida;
            for g in [es.entrada, es.salida] {
                for v in [g.largo_recta, g.radio_arco, g.barrido_arco] {
                    h.q64(v);
                }
                h.u64(g.perpendicular as u64);
            }
            h.q64(es.solape);
            h.u64(c.compensacion as u64);
            // Las esquinas, solo si no son las de fábrica (las huellas de antes siguen valiendo).
            if c.esquinas != cam_biblioteca::generador::Esquinas::Todas {
                h.u64(0x45_00 | c.esquinas as u64);
            }
            if let Some(ch) = c.chaflan {
                h.q64(ch.ancho);
                h.q64(ch.punta);
            }
        }
        // Lo de agujeros, rosca, ranura y grabado solo si no es lo de fábrica.
        if o.op.agujeros != cam_biblioteca::agujeros::ParamAgujeros::DE_FABRICA || o.op.grabado_ancho != Q64::CERO {
            let a = &o.op.agujeros;
            for v in [a.diametro, a.paso_radial, a.paso_helice, o.op.grabado_ancho] {
                h.q64(v);
            }
            h.u64(a.pasadas_rosca as u64 | (a.rosca_exterior as u64) << 8 | (a.rosca_izquierda as u64) << 9 | (a.tensor as u64) << 10);
        }
        // Lo del planeado solo si no es lo de fábrica.
        if o.op.planeado != cam_biblioteca::proceso::ParamPlaneado::DE_FABRICA {
            let pl = &o.op.planeado;
            for v in [pl.paso, pl.sobrepaso, pl.extension] {
                h.q64(v);
            }
            h.u64(pl.un_sentido as u64);
        }
        // Lo de la cajera solo si no es lo de fábrica.
        if o.op.cajera != cam_biblioteca::proceso::ParamCajera::DE_FABRICA {
            let c = &o.op.cajera;
            for v in [c.sobremetal_pared, c.sobremetal_piso, c.paso_z, c.paso_z_acabado, c.opciones.paso, c.opciones.separacion_acabado, c.opciones.helice, c.opciones.remecanizar, c.opciones.solape_abierta] {
                h.q64(v);
            }
            h.u64(c.pasadas_z_acabado as u64 | (c.opciones.acabados as u64) << 8 | (c.opciones.estrategia as u64) << 16 | (c.opciones.acabado_solo_al_fondo as u64) << 20 | (c.opciones.de_adentro as u64) << 21);
            // El ángulo de las filas, solo si lo hay (las huellas de antes siguen valiendo).
            if c.opciones.angulo != Q64::CERO {
                h.q64(c.opciones.angulo);
            }
        }
        // Los agujeros elegidos de las otras de agujeros, solo si los hay (las de antes
        // conservan su huella).
        if de_agujeros(o.op.tipo) && o.op.tipo != TipoOperacion::Perforado && (!o.agujeros.elegidos().is_empty() || o.agujeros.de.is_some()) {
            let (capa, elegidos) = self.agujeros_de(o);
            h.u64(0x4147_0000 | elegidos.len() as u64);
            for &e in elegidos {
                h.u64(e as u64);
            }
            for b in capa.como_str().bytes() {
                h.u64(b as u64);
            }
        }
        // Lo del perforado solo en los perforados (las demás conservan su huella).
        if o.op.tipo == TipoOperacion::Perforado {
            let (capa, elegidos) = self.agujeros_de(o);
            h.u64(elegidos.len() as u64);
            for &e in elegidos {
                h.u64(e as u64);
            }
            if o.agujeros.de.is_some() {
                for b in capa.como_str().bytes() {
                    h.u64(b as u64);
                }
            }
            let f = &o.op.perforado;
            h.u64(f.ciclo as u64 | (f.orden as u64) << 8 | (f.retorno_r as u64) << 16 | (f.comp_punta as u64) << 17 | (self.archivos.ciclos_fijos as u64) << 18);
            h.q64(f.picoteo);
            h.q64(f.espera);
            // El chaflán de la boca, solo si lo hay (las huellas de antes siguen valiendo).
            if f.chaflan != Q64::CERO {
                h.u64(0x6368_6166);
                h.q64(f.chaflan);
            }
        }
        h.0
    }

    /// ¿La operación `i` está sucia? (huérfana, o cambió algo de lo que usa).
    pub fn sucia(&self, i: usize, geometria: u64, material: &Material) -> bool {
        let o = &self.ops[i];
        o.huerfana || (o.op.activa && o.firma != self.huella(i, geometria, material))
    }

    /// Toma la huella de las operaciones elegidas por `elegida`: quedan al día.
    /// `geometria(i)` = la huella de la capa de la operación `i`, tomada del
    /// dibujo ANTES de generar (el generador reorienta los contornos).
    pub fn marcar_generadas(&mut self, material: &Material, mut geometria: impl FnMut(usize) -> u64, mut elegida: impl FnMut(usize) -> bool) {
        for i in 0..self.n_ops {
            if elegida(i) && !self.ops[i].huerfana {
                let g = geometria(i);
                self.ops[i].firma = self.huella(i, g, material);
            }
        }
    }

    /// El enlace de la operación `i` en alturas absolutas, y su profundidad.
    pub fn enlace_absoluto(&self, i: usize) -> (EnlaceOp, Profundidad) {
        let o = &self.ops[i];
        let e = &o.enlace;
        let tope = e.tope.resolver(Q64::CERO, self.tope_asociado(o));
        let retiro = e.retiro.resolver(tope, self.stock.z_seguro);
        let plano = e.plano_avance.resolver(tope, retiro);
        let despeje = e.despeje.map(|d| d.resolver(tope, retiro));
        let profundidad = match e.profundidad.modo {
            // El planeado con el tope atado al stock baja hasta la cara de la pieza.
            ModoAltura::Asociativo if o.op.tipo == TipoOperacion::Planeado && e.tope.modo == ModoAltura::Asociativo && self.stock.sobreespesor > Q64::CERO => Profundidad::Fija(tope),
            ModoAltura::Asociativo => o.op.profundidad,
            ModoAltura::Absoluto => Profundidad::Fija(tope - e.profundidad.valor),
            // Medida desde el tope, negativa hacia abajo.
            ModoAltura::Incremental => Profundidad::Fija(-e.profundidad.valor),
        };
        // Un plano de avance a la altura del retiro (o más arriba) no hace falta.
        let plano_avance = (plano < retiro).then_some(plano);
        (EnlaceOp { despeje, retiro: Some(retiro), plano_avance, tope }, profundidad)
    }

    /// El tope asociativo: la cara de arriba del material. Para el planeado es la del stock
    /// (la pieza más el sobreespesor); para las demás, la de la pieza (z = 0).
    fn tope_asociado(&self, o: &OperacionCam) -> Q64 {
        if o.op.tipo == TipoOperacion::Planeado { self.stock.sobreespesor } else { Q64::CERO }
    }

    /// Las cinco alturas de enlace en Z absoluta, como las muestra el diálogo:
    /// despeje (si hay), retiro, plano de avance, tope y fondo (si no es pasante).
    pub fn alturas_resueltas(&self, i: usize) -> [Option<Q64>; 5] {
        let e = &self.ops[i].enlace;
        let tope = e.tope.resolver(Q64::CERO, self.tope_asociado(&self.ops[i]));
        let retiro = e.retiro.resolver(tope, self.stock.z_seguro);
        let fondo = match self.enlace_absoluto(i).1 {
            Profundidad::Fija(d) => Some(tope - d),
            Profundidad::Pasante => None,
        };
        [e.despeje.map(|d| d.resolver(tope, retiro)), Some(retiro), Some(e.plano_avance.resolver(tope, retiro)), Some(tope), fondo]
    }

    /// El proceso para el generador: las operaciones activas y con origen, en orden.
    pub fn a_proceso(&self, material: Material) -> Proceso {
        self.a_proceso_de(material, u32::MAX)
    }

    /// Como `a_proceso`, solo con las marcadas en `mascara` (bit i = operación i).
    pub fn a_proceso_de(&self, material: Material, mascara: u32) -> Proceso {
        let mut ops = ListaFija::nueva();
        for (i, o) in self.ops[..self.n_ops].iter().enumerate() {
            if mascara >> i & 1 == 1 && o.op.activa && !o.huerfana {
                let mut op = o.op;
                (op.enlace, op.profundidad) = self.enlace_absoluto(i);
                op.capa = self.agujeros_de(o).0;
                let _ = ops.agregar(op);
            }
        }
        Proceso { material, setup: self.stock, operaciones: ops, ciclos_fijos: self.archivos.ciclos_fijos, almacen: 0 }
    }

    /// La tabla de radios que tendría el control (registro D = número T): el radio de
    /// las herramientas que compensan en el control, 0 en las demás (desgaste sin
    /// desgaste). `Err(T)` si una herramienta se usa en el control y por desgaste a
    /// la vez (el registro no puede tener las dos cosas).
    pub fn radios(&self, biblioteca: &Biblioteca, mascara: u32) -> Result<[Q64; cam_biblioteca::trayectoria::MAX_REGISTROS_D], u32> {
        use cam_biblioteca::generador::TipoCompensacion as C;
        let mut r = [Q64::CERO; cam_biblioteca::trayectoria::MAX_REGISTROS_D];
        let contornos = || self.indices_en_proceso(mascara).map(|i| &self.ops[i].op).filter(|o| matches!(o.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior));
        // En el control: los contornos que lo piden y los vaciados en bloque o por el tensor (la pared con G41 D).
        let en_control = |o: &&cam_biblioteca::proceso::Operacion| match o.tipo {
            TipoOperacion::Vaciado => o.cajera.opciones.estrategia.pared_en_el_control(),
            _ => o.contorno.compensacion.en_el_control(),
        };
        let con_registro = || self.indices_en_proceso(mascara).map(|i| &self.ops[i].op).filter(|o| matches!(o.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior | TipoOperacion::Vaciado));
        for o in con_registro().filter(en_control) {
            let t = o.herramienta;
            if contornos().any(|x| x.herramienta == t && matches!(x.contorno.compensacion, C::Desgaste | C::DesgasteInverso)) {
                return Err(t);
            }
            if let (Some(f), Some(slot)) = (biblioteca.buscar(t), r.get_mut(t as usize)) {
                *slot = f.herramienta.diametro.mul(Q64::MEDIO);
            }
        }
        Ok(r)
    }

    /// Las operaciones del gestor que entran en `a_proceso_de(_, mascara)`, en orden.
    pub fn indices_en_proceso(&self, mascara: u32) -> impl Iterator<Item = usize> + '_ {
        (0..self.n_ops).filter(move |&i| mascara >> i & 1 == 1 && self.ops[i].op.activa && !self.ops[i].huerfana)
    }

    /// Título en el árbol: «1 - Vaciado - [Cero: Arriba · G54] - [Plano herr.: Arriba] - comentario».
    pub fn titulo(&self, i: usize) -> TextoFijo<128> {
        let o = &self.ops[i];
        let mut t: TextoFijo<128> = TextoFijo::vacio();
        let cara = self.stock.cara.nombre();
        let origen = cam_biblioteca::generador::codigo_origen(self.stock.origen_trabajo);
        let _ = write!(t, "{} - {} - [Cero: {cara} · {origen}] - [Plano herr.: {cara}]", i + 1, nombre_tipo(o.op.tipo));
        if !o.comentario.esta_vacio() {
            let _ = write!(t, " - {}", o.comentario.como_str());
        }
        t
    }
}

/// ¿La herramienta `t` sirve para una operación de ese tipo? (fresa para todo
/// lo que corta de costado; broca para perforar).
fn herramienta_sirve(b: &Biblioteca, t: u32, tipo: TipoOperacion) -> bool {
    let Some(f) = b.buscar(t) else { return false };
    match tipo {
        TipoOperacion::Perforado => f.herramienta.perfora(),
        TipoOperacion::Grabado => true,
        _ => f.herramienta.corte_lateral == CorteLateral::Si,
    }
}

/// La operación que se propone para una clase de maquinados (la herramienta
/// elegida en el maquinado si sirve; si no, la fresa activa o la primera; una
/// broca perfora sus agujeros).
pub fn propuesta_de(f: &FuenteMaquinado, b: &Biblioteca) -> Fuente {
    let fresa = |t: u32| b.buscar(t).is_some_and(|x| x.herramienta.corte_lateral == CorteLateral::Si);
    // Lo que perfora (la broca, el escariador, el mandrinador, el avellanador, el macho).
    let broca = |t: u32| b.buscar(t).is_some_and(|x| x.herramienta.perfora());
    let auto = b.activa.filter(|&t| fresa(t)).or_else(|| b.iter().map(|x| x.numero_t).find(|&t| fresa(t))).unwrap_or(1);
    let (mut tipo, profundidad) = match f.mecanizado {
        Mecanizado::Exterior => (TipoOperacion::ContornoExterior, Profundidad::Pasante),
        Mecanizado::InteriorPasante => (TipoOperacion::ContornoInterior, Profundidad::Pasante),
        Mecanizado::Vaciado(d) => (TipoOperacion::Vaciado, Profundidad::Fija(d)),
        Mecanizado::Borde { medida, desde, exterior, .. } => (if exterior { TipoOperacion::ContornoExterior } else { TipoOperacion::ContornoInterior }, Profundidad::Fija(desde + medida)),
    };
    let elegida = f.herr != 0 && (fresa(f.herr) || broca(f.herr));
    // Un chaflán lo hace la fresa en V (si hay): la forma es la de la fresa.
    let en_v = || b.iter().find(|x| x.herramienta.corte_lateral == CorteLateral::Si && x.herramienta.tan_medio_angulo_punta().is_some_and(|t| t > Q64::CERO)).map(|x| x.numero_t);
    let auto = if matches!(f.mecanizado, Mecanizado::Borde { chaflan: true, .. }) { en_v().unwrap_or(auto) } else { auto };
    let herramienta = if elegida { f.herr } else { auto };
    if broca(herramienta) {
        tipo = TipoOperacion::Perforado;
    }
    let mut op = Operacion::nueva(tipo, Nombre::nuevo(f.capa.como_str()), herramienta);
    op.profundidad = profundidad;
    op.puentes = puentes_de(tipo);
    op.trama = f.trama;
    if let Mecanizado::Borde { medida, chaflan, desde, .. } = f.mecanizado {
        op.contorno.perfil = Some(cam_biblioteca::proceso::Perfil { medida, chaflan, desde });
        op.puentes = 0;
    }
    let mut nombre: TextoFijo<48> = TextoFijo::vacio();
    nombre.agregar(f.nombre.como_str());
    Fuente { origen: OrigenOp::Maquinado { hoja: f.hoja, k: f.k }, propuesta: op, herramienta_elegida: elegida, nombre }
}

/// La huella de lo que dibuja una capa. No depende del sentido de las figuras
/// ni de su orden (el generador reorienta y encadena los contornos): cada línea
/// con sus extremos ordenados, cada arco con barrido positivo, y las figuras se
/// suman (la suma no depende del orden).
pub fn huella_capa(elementos: &[Elemento], puntos: &[PuntoCapa], capa: &Nombre) -> u64 {
    let igual = |c: &Nombre| c.como_str().eq_ignore_ascii_case(capa.como_str());
    // Los crudos Q64 entran enteros (las dos mitades de 64 bits).
    let una = |vals: &[i128]| {
        let mut h = Fnv::nuevo();
        for &v in vals {
            h.u64(v as u64);
            h.u64((v >> 64) as u64);
        }
        h.0
    };
    let mut total: u64 = 0;
    let mut n: u64 = 0;
    for e in elementos.iter().filter(|e| igual(&e.capa)) {
        let h = match e.figura {
            Figura::Linea { a, b } => {
                let (p, q) = if (a.x.0, a.y.0) <= (b.x.0, b.y.0) { (a, b) } else { (b, a) };
                una(&[1, p.x.0, p.y.0, q.x.0, q.y.0])
            }
            Figura::Arco { c, r, ang, barrido } => {
                let (ini, ba) = if barrido.0 < 0 { (ang + barrido, -barrido) } else { (ang, barrido) };
                // El ángulo de inicio, módulo una vuelta (en un círculo completo no importa).
                let vuelta = Q64::PI.0 * 2;
                let ini = if ba.0 >= vuelta - 64 { 0 } else { ini.0.rem_euclid(vuelta) };
                una(&[2, c.x.0, c.y.0, r.0, ini, ba.0])
            }
        };
        total = total.wrapping_add(h);
        n += 1;
    }
    for p in puntos.iter().filter(|p| igual(&p.capa)) {
        total = total.wrapping_add(una(&[3, p.p.x.0, p.p.y.0]));
        n += 1;
    }
    una(&[total as i128, n as i128])
}

// ── Archivo ──────────────────────────────────────────────────────────

/// Error al leer la sección del gestor (línea relativa a la sección).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ErrorArchivoGestor {
    pub linea: u32,
    pub motivo: &'static str,
}

const fn texto_tipo(t: TipoOperacion) -> &'static str {
    match t {
        TipoOperacion::Perforado => "perforado",
        TipoOperacion::Grabado => "grabado",
        TipoOperacion::Vaciado => "vaciado",
        TipoOperacion::ContornoInterior => "interior",
        TipoOperacion::ContornoExterior => "exterior",
        TipoOperacion::Planeado => "planeado",
        TipoOperacion::FresadoCircular => "circular",
        TipoOperacion::MandrinadoHelicoidal => "helicoidal",
        TipoOperacion::FresadoRosca => "rosca",
        TipoOperacion::Ranura => "ranura",
        TipoOperacion::Relieve => "relieve",
        TipoOperacion::TalladoV => "en_v",
        TipoOperacion::Sierra => "sierra",
    }
}

const fn texto_modo(m: ModoAltura) -> &'static str {
    match m {
        ModoAltura::Absoluto => "abs",
        ModoAltura::Incremental => "inc",
        ModoAltura::Asociativo => "asoc",
    }
}

fn q(v: Q64) -> TextoFijo<32> {
    let mut b = [0u8; 48];
    TextoFijo::de(v.escribir_corto(6, &mut b))
}

impl GrupoMaquina {
    /// Escribe la sección `maquina` (va al final del archivo del trabajo).
    pub fn escribir(&self, mut salida: impl FnMut(&[u8])) {
        let mut linea = |t: core::fmt::Arguments| {
            let mut l: TextoFijo<200> = TextoFijo::vacio();
            let _ = l.write_fmt(t);
            l.agregar("\n");
            salida(l.como_bytes());
        };
        let si = |b: bool| if b { "si" } else { "no" };
        linea(format_args!("maquina {}", self.maquina.clave()));
        linea(format_args!("maquina.nombre = {}", self.nombre_maquina.como_str()));
        linea(format_args!("archivos.nc = {}", self.archivos.nombre_nc.como_str()));
        linea(format_args!("archivos.extension = {}", self.archivos.extension.como_str()));
        linea(format_args!("archivos.post = {}", self.archivos.post.como_str()));
        linea(format_args!("archivos.ciclos_fijos = {}", si(self.archivos.ciclos_fijos)));
        let h = &self.herramientas;
        linea(format_args!("herramientas.avance = {}", h.avance.clave()));
        linea(format_args!("herramientas.secuencial = {}", si(h.secuencial)));
        linea(format_args!("herramientas.repetidas = {}", si(h.avisar_repetidas)));
        linea(format_args!("herramientas.programa = {}", h.programa));
        linea(format_args!("herramientas.secuencia = {} {}", h.secuencia_inicio, h.secuencia_paso));
        linea(format_args!("stock.origen = {}", if self.stock.origen == Origen::Centro { "centro" } else { "esquina" }));
        linea(format_args!("stock.cara = {}", clave_cara(self.stock.cara)));
        linea(format_args!("stock.z_seguro = {}", q(self.stock.z_seguro).como_str()));
        linea(format_args!("stock.sobrepasada = {}", q(self.stock.sobrepasada).como_str()));
        if self.stock.origen_trabajo != 1 {
            linea(format_args!("stock.origen_trabajo = {}", cam_biblioteca::generador::codigo_origen(self.stock.origen_trabajo)));
        }
        if self.stock.sobreespesor != Q64::CERO {
            linea(format_args!("stock.sobreespesor = {}", q(self.stock.sobreespesor).como_str()));
        }
        let su = self.stock.sujecion;
        if su.tipo != TipoSujecion::Ninguna {
            linea(format_args!("stock.sujecion = {}", su.tipo.clave()));
            linea(format_args!("stock.sujecion.alto = {}", q(su.alto).como_str()));
            linea(format_args!("stock.sujecion.largo = {}", q(su.largo).como_str()));
            linea(format_args!("stock.sujecion.ancho = {}", q(su.ancho).como_str()));
            if su.tipo == TipoSujecion::Bridas {
                linea(format_args!("stock.sujecion.entra = {}", q(su.entra).como_str()));
                linea(format_args!("stock.sujecion.cantidad = {}", su.cantidad));
            }
        }
        for g in self.grupos() {
            linea(format_args!("grupo = {}", g.como_str()));
        }
        linea(format_args!("insercion = {}", self.insercion));
        if let Some(k) = self.grupo_insercion {
            linea(format_args!("grupo_insercion = {k}"));
        }
        for e in &self.excluidos[..self.n_excluidos] {
            match e {
                OrigenOp::Maquinado { hoja, k } => linea(format_args!("borrada = maquinado {hoja} {k}")),
                OrigenOp::Capa(c) => linea(format_args!("borrada = capa {}", c.como_str())),
                OrigenOp::Manual => {}
            }
        }
        for o in self.ops() {
            linea(format_args!("[op]"));
            linea(format_args!("grupo = {}", o.grupo));
            match o.origen {
                OrigenOp::Maquinado { hoja, k } => linea(format_args!("origen = maquinado {hoja} {k}")),
                OrigenOp::Capa(c) => linea(format_args!("origen = capa {}", c.como_str())),
                OrigenOp::Manual => linea(format_args!("origen = manual")),
            }
            linea(format_args!("nombre = {}", o.op.nombre.como_str()));
            linea(format_args!("tipo = {}", texto_tipo(o.op.tipo)));
            linea(format_args!("capa = {}", o.op.capa.como_str()));
            linea(format_args!("herramienta = {}", o.op.herramienta));
            match o.op.profundidad {
                Profundidad::Pasante => linea(format_args!("profundidad = pasante")),
                Profundidad::Fija(d) => linea(format_args!("profundidad = {}", q(d).como_str())),
            }
            linea(format_args!("sentido = {}", if o.op.sentido == Sentido::Concordante { "concordante" } else { "convencional" }));
            linea(format_args!("activa = {}", si(o.op.activa)));
            linea(format_args!("puentes = {}", o.op.puentes));
            linea(format_args!("paso_lateral = {}", q(o.op.paso_lateral).como_str()));
            linea(format_args!("sobremetal = {}", q(o.op.sobremetal).como_str()));
            if o.op.tipo == TipoOperacion::Relieve {
                linea(format_args!("relieve.estrategia = {}", o.op.relieve.clave()));
                linea(format_args!("relieve.direccion = {}", if o.op.relieve.en_y { "y" } else { "x" }));
            }
            match o.op.refrigerante {
                Refrigerante::DelMaterial => {}
                Refrigerante::Ninguno => linea(format_args!("refrigerante = ninguno")),
                Refrigerante::Inundacion => linea(format_args!("refrigerante = inundacion")),
                Refrigerante::Niebla => linea(format_args!("refrigerante = niebla")),
            }
            let e = &o.enlace;
            if let Some(d) = e.despeje {
                linea(format_args!("enlace.despeje = {} {}", q(d.valor).como_str(), texto_modo(d.modo)));
            }
            for (clave, a) in [("retiro", e.retiro), ("plano_avance", e.plano_avance), ("tope", e.tope), ("profundidad", e.profundidad)] {
                linea(format_args!("enlace.{clave} = {} {}", q(a.valor).como_str(), texto_modo(a.modo)));
            }
            // Siempre que no sean los de fábrica (la sincronización puede cambiar el tipo).
            if o.op.tipo == TipoOperacion::Perforado || o.op.perforado != Perforado::DE_FABRICA {
                let f = &o.op.perforado;
                linea(format_args!("perforado.ciclo = {}", f.ciclo.clave()));
                linea(format_args!("perforado.picoteo = {}", q(f.picoteo).como_str()));
                linea(format_args!("perforado.espera = {}", q(f.espera).como_str()));
                linea(format_args!("perforado.retorno = {}", if f.retorno_r { "r" } else { "inicial" }));
                linea(format_args!("perforado.orden = {}", f.orden.clave()));
                linea(format_args!("perforado.comp_punta = {}", si(f.comp_punta)));
                if f.chaflan != Q64::CERO {
                    linea(format_args!("perforado.chaflan = {}", q(f.chaflan).como_str()));
                }
            }
            if o.tipo_manual {
                linea(format_args!("tipo_manual = si"));
            }
            let ag = &o.op.agujeros;
            if *ag != cam_biblioteca::agujeros::ParamAgujeros::DE_FABRICA {
                // La ranura por el tensor, al final y solo si va (así los archivos de antes siguen valiendo).
                let tensor = if ag.tensor { " si" } else { "" };
                linea(format_args!("agujeros = {} {} {} {} {} {}{tensor}", q(ag.diametro).como_str(), q(ag.paso_radial).como_str(), q(ag.paso_helice).como_str(), ag.pasadas_rosca, si(ag.rosca_exterior), si(ag.rosca_izquierda)));
            }
            if o.op.grabado_ancho != Q64::CERO {
                linea(format_args!("grabado.ancho = {}", q(o.op.grabado_ancho).como_str()));
            }
            let pl = &o.op.planeado;
            if *pl != cam_biblioteca::proceso::ParamPlaneado::DE_FABRICA {
                linea(format_args!("planeado = {} {} {} {}", q(pl.paso).como_str(), q(pl.sobrepaso).como_str(), q(pl.extension).como_str(), si(pl.un_sentido)));
            }
            let cj = &o.op.cajera;
            if *cj != cam_biblioteca::proceso::ParamCajera::DE_FABRICA {
                let op = &cj.opciones;
                linea(format_args!("cajera.sobremetal = {} {}", q(cj.sobremetal_pared).como_str(), q(cj.sobremetal_piso).como_str()));
                linea(format_args!("cajera.z = {} {} {}", q(cj.paso_z).como_str(), cj.pasadas_z_acabado, q(cj.paso_z_acabado).como_str()));
                linea(format_args!("cajera.estrategia = {} {} {}", op.estrategia.clave(), q(op.paso).como_str(), si(op.de_adentro)));
                linea(format_args!("cajera.acabado = {} {} {}", op.acabados, q(op.separacion_acabado).como_str(), si(op.acabado_solo_al_fondo)));
                linea(format_args!("cajera.helice = {}", q(op.helice).como_str()));
                linea(format_args!("cajera.resto = {} {}", q(op.remecanizar).como_str(), q(op.solape_abierta).como_str()));
                if op.angulo != Q64::CERO {
                    linea(format_args!("cajera.angulo = {}", q(op.angulo).como_str()));
                }
            }
            let c = &o.op.contorno;
            if *c != ParamContorno::DE_FABRICA {
                linea(format_args!("contorno.sobremetal = {} {}", q(c.sobremetal_pared).como_str(), q(c.sobremetal_piso).como_str()));
                linea(format_args!("contorno.desbaste = {} {}", c.pasadas_desbaste, q(c.separacion_desbaste).como_str()));
                linea(format_args!("contorno.acabado = {} {} {}", c.pasadas_acabado, q(c.separacion_acabado).como_str(), si(c.acabado_solo_al_fondo)));
                linea(format_args!("contorno.z = {} {} {}", q(c.paso_z).como_str(), c.pasadas_z_acabado, q(c.paso_z_acabado).como_str()));
                let es = &c.entrada_salida;
                for (clave, g) in [("entrada", es.entrada), ("salida", es.salida)] {
                    linea(format_args!("contorno.{clave} = {} {} {} {}", q(g.largo_recta).como_str(), si(g.perpendicular), q(g.radio_arco).como_str(), q(g.barrido_arco).como_str()));
                }
                linea(format_args!("contorno.solape = {}", q(es.solape).como_str()));
                linea(format_args!("contorno.compensacion = {}", c.compensacion.clave()));
                if c.esquinas != cam_biblioteca::generador::Esquinas::Todas {
                    linea(format_args!("contorno.esquinas = {}", c.esquinas.clave()));
                }
                if let Some(ch) = c.chaflan {
                    linea(format_args!("contorno.chaflan = {} {}", q(ch.ancho).como_str(), q(ch.punta).como_str()));
                }
            }
            if let Some(de) = o.agujeros.de {
                match de {
                    OrigenOp::Maquinado { hoja, k } => linea(format_args!("agujeros.de = maquinado {hoja} {k}")),
                    OrigenOp::Capa(c) => linea(format_args!("agujeros.de = capa {}", c.como_str())),
                    OrigenOp::Manual => linea(format_args!("agujeros.de = manual")),
                }
            }
            for tanda in o.agujeros.elegidos().chunks(16) {
                let mut t: TextoFijo<160> = TextoFijo::vacio();
                for h in tanda {
                    let _ = write!(t, " {h:08x}");
                }
                linea(format_args!("agujeros.elegidos ={}", t.como_str()));
            }
            linea(format_args!("comentario = {}", o.comentario.como_str()));
            for (clave, r) in [("referencia.entrada", o.op.referencia.entrada), ("referencia.salida", o.op.referencia.salida)] {
                if let Some(r) = r {
                    linea(format_args!("{clave} = {} {}", q(r.x).como_str(), q(r.y).como_str()));
                }
            }
            for (clave, t) in [("texto.antes", &o.op.texto_antes), ("texto.despues", &o.op.texto_despues)] {
                if !t.esta_en_blanco() {
                    linea(format_args!("{clave} = {}", t.como_str().trim()));
                }
            }
            linea(format_args!("visible = {}", si(o.visible)));
            linea(format_args!("bloqueada = {}", si(o.bloqueada)));
            if o.huerfana {
                linea(format_args!("huerfana = si"));
            }
            linea(format_args!("firma = {:016x}", o.firma));
        }
    }

    /// Lee la sección `maquina` (empieza con «maquina fresadora|router»).
    pub fn leer(texto: &str) -> Result<GrupoMaquina, ErrorArchivoGestor> {
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        g.n_grupos = 0;
        let mut en_op = false;
        let mut insercion = None;
        for (i, l) in texto.lines().enumerate() {
            let error = |motivo: &'static str| ErrorArchivoGestor { linea: i as u32 + 1, motivo };
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            if let Some(m) = l.strip_prefix("maquina ") {
                g.maquina = match m.trim() {
                    "fresadora" => TipoMaquina::Fresadora,
                    "router" => TipoMaquina::Router,
                    _ => return Err(error("máquina desconocida")),
                };
                // Lo de fábrica de la máquina (un archivo viejo no trae las claves).
                g.archivos.ciclos_fijos = g.maquina == TipoMaquina::Fresadora;
                g.nombre_maquina = TextoFijo::de(g.maquina.nombre());
                continue;
            }
            if l == "[op]" {
                if g.n_ops == MAX_OPS {
                    return Err(error("demasiadas operaciones"));
                }
                g.ops[g.n_ops] = OP_VACIA;
                g.n_ops += 1;
                en_op = true;
                continue;
            }
            let (clave, valor) = l.split_once('=').map(|(a, b)| (a.trim(), b.trim())).ok_or(error("se esperaba «clave = valor»"))?;
            let num = |v: &str| v.parse::<u32>().map_err(|_| error("número mal escrito"));
            let medida = |v: &str| Q64::leer(v.as_bytes()).ok_or(error("medida mal escrita"));
            let sino = |v: &str| match v {
                "si" => Ok(true),
                "no" => Ok(false),
                _ => Err(error("se esperaba si o no")),
            };
            if !en_op {
                match clave {
                    "maquina.nombre" if !valor.is_empty() => g.nombre_maquina = TextoFijo::de(valor),
                    "archivos.nc" => g.archivos.nombre_nc = TextoFijo::de(valor),
                    "archivos.extension" => g.archivos.extension = TextoFijo::de(valor),
                    "archivos.post" => g.archivos.post = TextoFijo::de(valor),
                    "archivos.ciclos_fijos" => g.archivos.ciclos_fijos = sino(valor)?,
                    "herramientas.avance" => g.herramientas.avance = CalculoAvance::de_clave(valor).ok_or(error("cálculo de avance desconocido"))?,
                    "herramientas.secuencial" => g.herramientas.secuencial = sino(valor)?,
                    "herramientas.repetidas" => g.herramientas.avisar_repetidas = sino(valor)?,
                    "herramientas.programa" => g.herramientas.programa = num(valor)?,
                    "herramientas.secuencia" => {
                        let (a, b) = valor.split_once(' ').ok_or(error("secuencia: inicio y paso"))?;
                        g.herramientas.secuencia_inicio = num(a.trim())?;
                        g.herramientas.secuencia_paso = num(b.trim())?;
                    }
                    "stock.origen" => {
                        g.stock.origen = match valor {
                            "centro" => Origen::Centro,
                            "esquina" => Origen::Esquina,
                            _ => return Err(error("origen desconocido")),
                        }
                    }
                    "stock.cara" => g.stock.cara = CARAS_MECANIZADO.iter().copied().find(|c| clave_cara(*c) == valor).ok_or(error("cara desconocida"))?,
                    "stock.z_seguro" => g.stock.z_seguro = medida(valor)?,
                    "stock.sobrepasada" => g.stock.sobrepasada = medida(valor)?,
                    "stock.sobreespesor" => g.stock.sobreespesor = medida(valor)?,
                    "stock.sujecion" => g.stock.sujecion = Sujecion::de_tipo(TipoSujecion::de_clave(valor).ok_or(error("sujeción: ninguna, morsa o bridas"))?),
                    "stock.sujecion.alto" => g.stock.sujecion.alto = medida(valor)?,
                    "stock.sujecion.largo" => g.stock.sujecion.largo = medida(valor)?,
                    "stock.sujecion.ancho" => g.stock.sujecion.ancho = medida(valor)?,
                    "stock.sujecion.entra" => g.stock.sujecion.entra = medida(valor)?,
                    "stock.sujecion.cantidad" => g.stock.sujecion.cantidad = valor.parse().map_err(|_| error("sujeción: 2 o 4 bridas"))?,
                    "stock.origen_trabajo" => g.stock.origen_trabajo = cam_biblioteca::proceso::origen_de(valor).ok_or(error("origen de trabajo: de G54 a G59"))?,
                    "grupo" => {
                        if g.n_grupos == MAX_GRUPOS {
                            return Err(error("demasiados grupos"));
                        }
                        g.grupos[g.n_grupos] = TextoFijo::de(valor);
                        g.n_grupos += 1;
                    }
                    "insercion" => insercion = Some(num(valor)? as usize),
                    "grupo_insercion" => g.grupo_insercion = Some(num(valor)? as u8),
                    "borrada" => {
                        let o = leer_origen(valor).ok_or(error("origen mal escrito"))?;
                        if g.n_excluidos == MAX_OPS {
                            return Err(error("demasiadas borradas"));
                        }
                        g.excluidos[g.n_excluidos] = o;
                        g.n_excluidos += 1;
                    }
                    _ => return Err(error("clave desconocida")),
                }
                continue;
            }
            let o = &mut g.ops[g.n_ops - 1];
            let altura = |v: &str| -> Result<Altura, ErrorArchivoGestor> {
                let (a, m) = v.split_once(' ').ok_or(error("altura: valor y modo"))?;
                let modo = match m.trim() {
                    "abs" => ModoAltura::Absoluto,
                    "inc" => ModoAltura::Incremental,
                    "asoc" => ModoAltura::Asociativo,
                    _ => return Err(error("modo de altura desconocido")),
                };
                Ok(Altura { valor: medida(a.trim())?, modo })
            };
            match clave {
                "grupo" => o.grupo = num(valor)? as u8,
                "origen" => o.origen = leer_origen(valor).ok_or(error("origen mal escrito"))?,
                "nombre" => o.op.nombre = Nombre::nuevo(valor),
                "tipo" => o.op.tipo = TIPOS_OPERACION.iter().copied().find(|t| texto_tipo(*t) == valor).ok_or(error("tipo de operación desconocido"))?,
                "capa" => o.op.capa = Nombre::nuevo(valor),
                "herramienta" => o.op.herramienta = num(valor)?,
                "profundidad" => o.op.profundidad = if valor == "pasante" { Profundidad::Pasante } else { Profundidad::Fija(medida(valor)?) },
                "sentido" => {
                    o.op.sentido = match valor {
                        "concordante" => Sentido::Concordante,
                        "convencional" => Sentido::Convencional,
                        _ => return Err(error("sentido desconocido")),
                    }
                }
                "activa" => o.op.activa = sino(valor)?,
                "puentes" => o.op.puentes = num(valor)?.min(cam_biblioteca::proceso::MAX_PUENTES as u32) as u8,
                "paso_lateral" => o.op.paso_lateral = medida(valor)?,
                "sobremetal" => o.op.sobremetal = medida(valor)?,
                "relieve.estrategia" => o.op.relieve = o.op.relieve.con_clave(valor).ok_or(error("estrategia del relieve desconocida"))?,
                "relieve.direccion" => {
                    o.op.relieve.en_y = match valor {
                        "y" => true,
                        "x" => false,
                        _ => return Err(error("dirección del relieve desconocida")),
                    }
                }
                "refrigerante" => {
                    o.op.refrigerante = match valor {
                        "material" => Refrigerante::DelMaterial,
                        "inundacion" => Refrigerante::Inundacion,
                        "niebla" => Refrigerante::Niebla,
                        "ninguno" => Refrigerante::Ninguno,
                        _ => return Err(error("refrigerante desconocido")),
                    }
                }
                "enlace.despeje" => o.enlace.despeje = Some(altura(valor)?),
                "enlace.retiro" => o.enlace.retiro = altura(valor)?,
                "enlace.plano_avance" => o.enlace.plano_avance = altura(valor)?,
                "enlace.tope" => o.enlace.tope = altura(valor)?,
                "enlace.profundidad" => o.enlace.profundidad = altura(valor)?,
                "perforado.ciclo" => o.op.perforado.ciclo = CICLOS.iter().copied().find(|c| c.clave() == valor).ok_or(error("ciclo de perforado desconocido"))?,
                "perforado.picoteo" => o.op.perforado.picoteo = medida(valor)?.max(Q64::CERO),
                "perforado.espera" => o.op.perforado.espera = medida(valor)?.max(Q64::CERO),
                "perforado.retorno" => {
                    o.op.perforado.retorno_r = match valor {
                        "r" => true,
                        "inicial" => false,
                        _ => return Err(error("retorno: r o inicial")),
                    }
                }
                "perforado.orden" => o.op.perforado.orden = ORDENES.iter().copied().find(|c| c.clave() == valor).ok_or(error("orden de los puntos desconocido"))?,
                "perforado.comp_punta" => o.op.perforado.comp_punta = sino(valor)?,
                "perforado.chaflan" => o.op.perforado.chaflan = medida(valor)?.max(Q64::CERO),
                "contorno.entrada" | "contorno.salida" => {
                    let mut partes = valor.split_whitespace();
                    let mut sig = || partes.next().ok_or(error("entrada o salida: largo, perpendicular, radio y barrido"));
                    let g = cam_biblioteca::generador::Guia { largo_recta: medida(sig()?)?, perpendicular: sino(sig()?)?, radio_arco: medida(sig()?)?, barrido_arco: medida(sig()?)? };
                    let es = &mut o.op.contorno.entrada_salida;
                    if clave == "contorno.entrada" {
                        es.entrada = g;
                    } else {
                        es.salida = g;
                    }
                }
                "contorno.solape" => o.op.contorno.entrada_salida.solape = medida(valor)?,
                "tipo_manual" => o.tipo_manual = sino(valor)?,
                "grabado.ancho" => o.op.grabado_ancho = medida(valor)?,
                "agujeros" => {
                    let mut partes = valor.split_whitespace();
                    let mut sig = || partes.next().ok_or(error("agujeros: diámetro, paso radial, paso de la hélice, pasadas, exterior e izquierda"));
                    o.op.agujeros = cam_biblioteca::agujeros::ParamAgujeros {
                        diametro: medida(sig()?)?,
                        paso_radial: medida(sig()?)?,
                        paso_helice: medida(sig()?)?,
                        pasadas_rosca: num(sig()?)?.clamp(1, 255) as u8,
                        rosca_exterior: sino(sig()?)?,
                        rosca_izquierda: sino(sig()?)?,
                        tensor: false,
                    };
                    if let Some(t) = partes.next() {
                        o.op.agujeros.tensor = sino(t)?;
                    }
                }
                "planeado" => {
                    let mut partes = valor.split_whitespace();
                    let mut sig = || partes.next().ok_or(error("planeado: paso, sobrepaso, extensión y un sentido"));
                    o.op.planeado = cam_biblioteca::proceso::ParamPlaneado { paso: medida(sig()?)?, sobrepaso: medida(sig()?)?, extension: medida(sig()?)?, un_sentido: sino(sig()?)? };
                }
                "cajera.angulo" => o.op.cajera.opciones.angulo = medida(valor.trim())?,
                "cajera.resto" => {
                    let (a, b) = valor.split_once(' ').ok_or(error("cajera.resto: remecanizar y solape abierta"))?;
                    o.op.cajera.opciones.remecanizar = medida(a.trim())?;
                    o.op.cajera.opciones.solape_abierta = medida(b.trim())?;
                }
                "cajera.sobremetal" | "cajera.z" | "cajera.estrategia" | "cajera.acabado" | "cajera.helice" => {
                    let mut partes = valor.split_whitespace();
                    let mut sig = || partes.next().ok_or(error("faltan valores de la cajera"));
                    let c = &mut o.op.cajera;
                    match clave {
                        "cajera.sobremetal" => {
                            c.sobremetal_pared = medida(sig()?)?;
                            c.sobremetal_piso = medida(sig()?)?;
                        }
                        "cajera.z" => {
                            c.paso_z = medida(sig()?)?;
                            c.pasadas_z_acabado = num(sig()?)?.min(255) as u8;
                            c.paso_z_acabado = medida(sig()?)?;
                        }
                        "cajera.estrategia" => {
                            let e = sig()?;
                            c.opciones.estrategia = cam_biblioteca::generador::ESTRATEGIAS_CAJERA.iter().copied().find(|x| x.clave() == e).ok_or(error("estrategia desconocida"))?;
                            c.opciones.paso = medida(sig()?)?;
                            c.opciones.de_adentro = sino(sig()?)?;
                        }
                        "cajera.acabado" => {
                            c.opciones.acabados = num(sig()?)?.min(255) as u8;
                            c.opciones.separacion_acabado = medida(sig()?)?;
                            c.opciones.acabado_solo_al_fondo = sino(sig()?)?;
                        }
                        _ => c.opciones.helice = medida(sig()?)?,
                    }
                }
                "contorno.chaflan" => {
                    let (a, b) = valor.split_once(' ').ok_or(error("chaflán: ancho y punta"))?;
                    o.op.contorno.chaflan = Some(cam_biblioteca::proceso::Chaflan { ancho: medida(a.trim())?, punta: medida(b.trim())? });
                }
                "contorno.esquinas" => o.op.contorno.esquinas = cam_biblioteca::generador::ESQUINAS.iter().copied().find(|e| e.clave() == valor).ok_or(error("esquinas desconocidas"))?,
                "contorno.compensacion" => o.op.contorno.compensacion = cam_biblioteca::generador::TIPOS_COMPENSACION.iter().copied().find(|c| c.clave() == valor).ok_or(error("compensación desconocida"))?,
                "contorno.sobremetal" | "contorno.desbaste" | "contorno.acabado" | "contorno.z" => {
                    let mut partes = valor.split_whitespace();
                    let mut sig = || partes.next().ok_or(error("faltan valores del contorno"));
                    let c = &mut o.op.contorno;
                    match clave {
                        "contorno.sobremetal" => {
                            c.sobremetal_pared = medida(sig()?)?;
                            c.sobremetal_piso = medida(sig()?)?;
                        }
                        "contorno.desbaste" => {
                            c.pasadas_desbaste = num(sig()?)?.min(16) as u8;
                            c.separacion_desbaste = medida(sig()?)?;
                        }
                        "contorno.acabado" => {
                            c.pasadas_acabado = num(sig()?)?.min(16) as u8;
                            c.separacion_acabado = medida(sig()?)?;
                            c.acabado_solo_al_fondo = sino(sig()?)?;
                        }
                        _ => {
                            c.paso_z = medida(sig()?)?;
                            c.pasadas_z_acabado = num(sig()?)?.min(255) as u8;
                            c.paso_z_acabado = medida(sig()?)?;
                        }
                    }
                }
                "agujeros.de" => o.agujeros.de = Some(leer_origen(valor).ok_or(error("origen mal escrito"))?),
                "agujeros.elegidos" => {
                    for h in valor.split_whitespace() {
                        let h = u32::from_str_radix(h, 16).map_err(|_| error("agujero mal escrito"))?;
                        if !o.agujeros.alternar(h) {
                            return Err(error("demasiados agujeros elegidos"));
                        }
                    }
                }
                "comentario" => o.comentario = TextoFijo::de(valor),
                "texto.antes" => o.op.texto_antes = cam_biblioteca::proceso::TextoPrograma::nuevo(valor),
                "referencia.entrada" | "referencia.salida" => {
                    let mut partes = valor.split_whitespace();
                    let mut sig = || partes.next().ok_or(error("referencia: X e Y"));
                    let q = Some(motor::q64::Punto2::new(medida(sig()?)?, medida(sig()?)?));
                    if clave == "referencia.entrada" {
                        o.op.referencia.entrada = q;
                    } else {
                        o.op.referencia.salida = q;
                    }
                }
                "texto.despues" => o.op.texto_despues = cam_biblioteca::proceso::TextoPrograma::nuevo(valor),
                "visible" => o.visible = sino(valor)?,
                "bloqueada" => o.bloqueada = sino(valor)?,
                "huerfana" => o.huerfana = sino(valor)?,
                "firma" => o.firma = u64::from_str_radix(valor, 16).map_err(|_| error("firma mal escrita"))?,
                _ => return Err(error("clave desconocida")),
            }
        }
        if g.n_grupos == 0 {
            g.grupos[0] = TextoFijo::de("Grupo de trayectorias-1");
            g.n_grupos = 1;
        }
        let n_grupos = g.n_grupos;
        if g.ops().iter().any(|o| o.grupo as usize >= n_grupos) {
            return Err(ErrorArchivoGestor { linea: 0, motivo: "una operación es de un grupo que no existe" });
        }
        g.insercion = insercion.unwrap_or(g.n_ops).min(g.n_ops);
        if g.grupo_insercion.is_some_and(|k| k as usize >= g.n_grupos) {
            return Err(ErrorArchivoGestor { linea: 0, motivo: "la flecha apunta a un grupo que no existe" });
        }
        Ok(g)
    }
}

fn leer_origen(valor: &str) -> Option<OrigenOp> {
    if valor == "manual" {
        Some(OrigenOp::Manual)
    } else if let Some(c) = valor.strip_prefix("capa ") {
        Some(OrigenOp::Capa(Nombre::nuevo(c.trim())))
    } else {
        let (h, k) = valor.strip_prefix("maquinado ")?.split_once(' ')?;
        Some(OrigenOp::Maquinado { hoja: h.trim().parse().ok()?, k: k.trim().parse().ok()? })
    }
}

const fn clave_cara(c: CaraMecanizado) -> &'static str {
    match c {
        CaraMecanizado::Arriba => "arriba",
        CaraMecanizado::Abajo => "abajo",
        CaraMecanizado::Frente => "frente",
        CaraMecanizado::Atras => "atras",
        CaraMecanizado::Izquierda => "izquierda",
        CaraMecanizado::Derecha => "derecha",
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use motor::q64::Punto2;

    fn fuente(hoja: u8, k: u16, capa: &str, m: Mecanizado, herr: u32, b: &Biblioteca) -> Fuente {
        let f = FuenteMaquinado { trama: None, hoja, k, capa: TextoFijo::de(capa), mecanizado: m, herr, nombre: TextoFijo::de(capa) };
        propuesta_de(&f, b)
    }

    fn g_fuente_dummy(b: &Biblioteca) -> Fuente {
        fuente(3, 1, "CORTE 5", Mecanizado::Vaciado(Q64::de_fraccion(25, 4)), 0, b)
    }

    fn material() -> Material {
        Proceso::default().material
    }

    #[test]
    fn crea_en_el_orden_recomendado_y_no_duplica() {
        let b = Biblioteca::de_fabrica();
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        let pieza = fuente(3, 0, "PIEZA", Mecanizado::Exterior, 0, &b);
        let rebaje = fuente(3, 1, "CORTE 5", Mecanizado::Vaciado(Q64::de_entero(5)), 0, &b);
        let agujeros = fuente(3, 2, "CORTE PASANTE", Mecanizado::InteriorPasante, 4, &b);
        g.sincronizar(&[pieza, rebaje, agujeros], &b).unwrap();
        let tipos: std::vec::Vec<_> = g.ops().iter().map(|o| o.op.tipo).collect();
        assert_eq!(tipos, [TipoOperacion::Perforado, TipoOperacion::Vaciado, TipoOperacion::ContornoExterior], "la broca perfora; el contorno exterior al final");
        assert_eq!(g.ops()[0].op.herramienta, 4);
        assert_eq!(g.insercion, 3, "la flecha queda al final");
        g.sincronizar(&[pieza, rebaje, agujeros], &b).unwrap();
        assert_eq!(g.ops().len(), 3, "sincronizar otra vez no duplica");
        assert_eq!(g.titulo(1).como_str(), "2 - Vaciado - [Cero: Arriba · G54] - [Plano herr.: Arriba] - CORTE 5");
    }

    #[test]
    fn ordenar_por_herramienta_cambia_menos_sin_desordenar_lo_que_importa() {
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        let op = |capa: &str, tipo: TipoOperacion, t: u32, k: u16| {
            let mut o = OP_VACIA;
            o.op.tipo = tipo;
            o.op.capa = Nombre::nuevo(capa);
            o.op.herramienta = t;
            o.op.activa = true;
            o.origen = OrigenOp::Maquinado { hoja: 3, k };
            o
        };
        use TipoOperacion::*;
        let lista = [
            op("CARA", Planeado, 5, 0),
            op("H7", Perforado, 10, 1),
            op("REBAJE", Vaciado, 1, 2),
            op("H7", Perforado, 11, 3),
            op("HUECO", ContornoInterior, 1, 4),
            op("H7", Perforado, 12, 5),
            op("M6", Perforado, 10, 6),
            op("PIEZA", ContornoExterior, 1, 7),
        ];
        for (i, o) in lista.iter().enumerate() {
            g.insertar(i, *o).unwrap();
        }
        // Otro grupo: no se mezcla con el primero.
        g.grupo_nuevo_al_final().unwrap();
        let mut otro = op("OTRA", Vaciado, 10, 8);
        otro.grupo = 1;
        g.insertar(8, otro).unwrap();
        assert_eq!(g.cambios_de_herramienta(), 9);
        assert_eq!(g.ordenar_por_herramienta(), (9, 7));
        let ks: std::vec::Vec<u16> = g.ops().iter().map(|o| match o.origen { OrigenOp::Maquinado { k, .. } => k, _ => 99 }).collect();
        // El planeado primero; la broca de M6 se junta con la de H7; la cajera y el hueco con la
        // T1; el avellanador y el escariador de H7 siguen después de su broca y en su orden; el
        // contorno de afuera, último; el otro grupo, en el suyo.
        assert_eq!(ks, [0, 1, 6, 2, 4, 3, 5, 7, 8]);
        assert!(g.ops()[..8].iter().all(|o| o.grupo == 0) && g.ops()[8].grupo == 1);
        // Ordenado ya, no cambia más.
        assert_eq!(g.ordenar_por_herramienta(), (7, 7));
        // Una que no entra al programa no arrastra a nadie ni cuenta.
        let mut g2 = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        let mut apagada = op("B", Vaciado, 2, 1);
        apagada.op.activa = false;
        for (i, o) in [op("A", Vaciado, 1, 0), apagada, op("C", Vaciado, 2, 2), op("D", Vaciado, 1, 3)].iter().enumerate() {
            g2.insertar(i, *o).unwrap();
        }
        assert_eq!(g2.ordenar_por_herramienta(), (3, 2));
        let ks: std::vec::Vec<u16> = g2.ops().iter().map(|o| match o.origen { OrigenOp::Maquinado { k, .. } => k, _ => 99 }).collect();
        assert_eq!(ks, [0, 3, 1, 2]);
        // El remecanizado y los agujeros de otra operación no pasan adelante.
        let mut g3 = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        let mut resto = op("R", Vaciado, 1, 2);
        resto.op.cajera.opciones.remecanizar = Q64::de_entero(10);
        let mut centrar = op("X", Perforado, 1, 4);
        centrar.agujeros.de = Some(OrigenOp::Maquinado { hoja: 3, k: 3 });
        for (i, o) in [op("A", Vaciado, 1, 0), op("B", Vaciado, 2, 1), resto, op("Y", Perforado, 3, 3), centrar].iter().enumerate() {
            g3.insertar(i, *o).unwrap();
        }
        assert_eq!(g3.ordenar_por_herramienta(), (5, 5), "nada se puede juntar");
    }

    #[test]
    fn respeta_lo_editado_y_marca_huerfanas() {
        let b = Biblioteca::de_fabrica();
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        let rebaje = fuente(3, 1, "CORTE 5", Mecanizado::Vaciado(Q64::de_entero(5)), 0, &b);
        g.sincronizar(&[rebaje], &b).unwrap();
        let o = g.op_mut(0).unwrap();
        o.op.sentido = Sentido::Convencional;
        o.comentario = TextoFijo::de("a mano");
        // El maquinado cambia de profundidad: lo asociativo sigue, lo editado queda.
        let mas_hondo = fuente(3, 1, "CORTE 8", Mecanizado::Vaciado(Q64::de_entero(8)), 0, &b);
        g.sincronizar(&[mas_hondo], &b).unwrap();
        let o = g.ops()[0];
        assert_eq!((o.op.profundidad, o.op.capa.como_str()), (Profundidad::Fija(Q64::de_entero(8)), "CORTE 8"));
        assert_eq!((o.op.sentido, o.comentario.como_str()), (Sentido::Convencional, "a mano"));
        // El maquinado desaparece: la operación queda huérfana, no se borra.
        g.sincronizar(&[], &b).unwrap();
        assert!(g.ops()[0].huerfana);
        assert!(g.sucia(0, 0, &material()));
        assert!(g.a_proceso(material()).operaciones.esta_vacia(), "una huérfana no se genera");
        g.sincronizar(&[mas_hondo], &b).unwrap();
        assert!(!g.ops()[0].huerfana, "si vuelve, se recupera");
    }

    #[test]
    fn la_huella_dice_cuando_esta_sucia() {
        let b = Biblioteca::de_fabrica();
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        g.sincronizar(&[fuente(3, 1, "CORTE 5", Mecanizado::Vaciado(Q64::de_entero(5)), 0, &b)], &b).unwrap();
        let m = material();
        let linea = |x: i64| Elemento { figura: Figura::Linea { a: Punto2::de_enteros(0, 0), b: Punto2::de_enteros(x, 0) }, capa: Nombre::nuevo("CORTE 5"), entidad: 0 };
        let geo = huella_capa(&[linea(10)], &[], &Nombre::nuevo("corte 5"));
        assert!(g.sucia(0, geo, &m), "nunca se generó");
        g.marcar_generadas(&m, |_| geo, |_| true);
        assert!(!g.sucia(0, geo, &m));
        assert!(g.sucia(0, huella_capa(&[linea(11)], &[], &Nombre::nuevo("CORTE 5")), &m), "cambió la geometría");
        g.op_mut(0).unwrap().op.herramienta = 2;
        assert!(g.sucia(0, geo, &m), "cambió la herramienta");
        g.op_mut(0).unwrap().op.herramienta = 1;
        g.stock.z_seguro = Q64::de_entero(10);
        assert!(g.sucia(0, geo, &m), "cambió el stock");
        g.stock.z_seguro = Proceso::default().setup.z_seguro;
        assert!(!g.sucia(0, geo, &m), "todo como estaba");
        g.op_mut(0).unwrap().op.activa = false;
        assert!(!g.sucia(0, geo + 1, &m), "una desactivada no se regenera");
    }

    #[test]
    fn la_huella_no_depende_del_sentido_ni_del_orden() {
        let c = Nombre::nuevo("PIEZA");
        let l = |a: (i64, i64), b: (i64, i64)| Elemento { figura: Figura::Linea { a: Punto2::de_enteros(a.0, a.1), b: Punto2::de_enteros(b.0, b.1) }, capa: c, entidad: 0 };
        let arco = |ang: Q64, barrido: Q64| Elemento { figura: Figura::Arco { c: Punto2::de_enteros(5, 5), r: Q64::de_entero(3), ang, barrido }, capa: c, entidad: 0 };
        let ida = [l((0, 0), (10, 0)), l((10, 0), (10, 5)), arco(Q64::CERO, Q64::PI_2)];
        let vuelta = [arco(Q64::PI_2, -Q64::PI_2), l((10, 5), (10, 0)), l((10, 0), (0, 0))];
        assert_eq!(huella_capa(&ida, &[], &c), huella_capa(&vuelta, &[], &c));
        let otra = [l((0, 0), (10, 0)), l((10, 0), (10, 6)), arco(Q64::CERO, Q64::PI_2)];
        assert_ne!(huella_capa(&ida, &[], &c), huella_capa(&otra, &[], &c));
        assert_ne!(huella_capa(&ida[..2], &[], &c), huella_capa(&ida, &[], &c), "una figura menos");
    }

    #[test]
    fn la_flecha_de_insercion_manda() {
        let b = Biblioteca::de_fabrica();
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        let pieza = fuente(3, 0, "PIEZA", Mecanizado::Exterior, 0, &b);
        g.sincronizar(&[pieza], &b).unwrap();
        g.nuevo_grupo("Interior").unwrap();
        // La flecha al principio: la nueva entra ahí y en el grupo de esa posición.
        g.insercion = 0;
        let rebaje = fuente(3, 1, "CORTE 5", Mecanizado::Vaciado(Q64::de_entero(5)), 0, &b);
        g.sincronizar(&[pieza, rebaje], &b).unwrap();
        assert_eq!(g.ops()[0].op.tipo, TipoOperacion::Vaciado);
        assert_eq!(g.insercion, 1, "la flecha queda después de la nueva");
    }

    #[test]
    fn editar_las_operaciones() {
        let b = Biblioteca::de_fabrica();
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        let pieza = fuente(3, 0, "PIEZA", Mecanizado::Exterior, 0, &b);
        let rebaje = fuente(3, 1, "CORTE 5", Mecanizado::Vaciado(Q64::de_entero(5)), 0, &b);
        g.sincronizar(&[pieza, rebaje], &b).unwrap();
        // Subir el contorno: queda primero.
        assert_eq!(g.mover(1, -1), Some(0));
        assert_eq!(g.ops()[0].op.tipo, TipoOperacion::ContornoExterior);
        assert_eq!(g.mover(0, -1), None, "no hay más arriba");
        // Otro grupo: al bajar la última, primero cambia de grupo.
        let ext = g.nuevo_grupo("Exterior").unwrap();
        g.op_mut(1).unwrap().grupo = ext as u8;
        assert_eq!(g.mover(0, 1), Some(0));
        assert_eq!(g.ops()[0].grupo as usize, ext, "entró al grupo de abajo sin moverse");
        // Copiar después: una más, y la sincronización actualiza las dos.
        assert_eq!(g.copiar_despues(1), Ok(2));
        assert_eq!(g.ops().len(), 3);
        let mas_hondo = fuente(3, 1, "CORTE 7", Mecanizado::Vaciado(Q64::de_entero(7)), 0, &b);
        g.sincronizar(&[pieza, mas_hondo], &b).unwrap();
        assert!(g.ops().iter().filter(|o| o.op.capa.como_str() == "CORTE 7").count() == 2, "original y copia siguen al maquinado");
        // Ocultar y mostrar.
        g.alternar_visibles(0b011);
        assert!(!g.ops()[0].visible && !g.ops()[1].visible && g.ops()[2].visible);
        g.alternar_visibles(0b011);
        assert!(g.ops()[0].visible && g.ops()[1].visible);
        // Borrar las dos del rebaje: no vuelven al sincronizar (hasta restaurar).
        g.borrar(0b110);
        assert_eq!(g.ops().len(), 1);
        g.sincronizar(&[pieza, mas_hondo], &b).unwrap();
        assert_eq!(g.ops().len(), 1, "borrada a propósito: no se recrea");
        g.restaurar_borradas();
        g.sincronizar(&[pieza, mas_hondo], &b).unwrap();
        assert_eq!(g.ops().len(), 2);
    }

    #[test]
    fn activar_bloquear_y_grupo_nuevo() {
        let b = Biblioteca::de_fabrica();
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        let pieza = fuente(3, 0, "PIEZA", Mecanizado::Exterior, 0, &b);
        let rebaje = fuente(3, 1, "CORTE 5", Mecanizado::Vaciado(Q64::de_entero(5)), 0, &b);
        g.sincronizar(&[pieza], &b).unwrap();
        g.alternar_activas(0b1);
        assert!(!g.ops()[0].op.activa);
        assert!(g.a_proceso(material()).operaciones.esta_vacia(), "desactivada no entra");
        g.alternar_activas(0b1);
        assert!(g.ops()[0].op.activa);
        g.alternar_bloqueadas(0b1);
        let mas_hondo = fuente(3, 0, "PIEZA", Mecanizado::InteriorPasante, 0, &b);
        g.sincronizar(&[mas_hondo], &b).unwrap();
        assert_eq!(g.ops()[0].op.tipo, TipoOperacion::ContornoExterior, "bloqueada: no la toca la sincronización");
        g.alternar_activas(0b1);
        assert!(g.ops()[0].op.activa, "bloqueada: tampoco se desactiva");
        g.alternar_bloqueadas(0b1);
        // Grupo nuevo: lo próximo entra ahí.
        let k = g.grupo_nuevo_al_final().unwrap();
        assert_eq!(g.grupos()[k].como_str(), "Grupo de trayectorias-2");
        g.sincronizar(&[pieza, rebaje], &b).unwrap();
        assert_eq!(g.ops().iter().find(|o| o.op.capa.como_str() == "CORTE 5").unwrap().grupo as usize, k);
    }

    #[test]
    fn el_enlace_se_resuelve_a_alturas_absolutas() {
        let b = Biblioteca::de_fabrica();
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        g.sincronizar(&[fuente(3, 1, "CORTE 5", Mecanizado::Vaciado(Q64::de_entero(5)), 0, &b)], &b).unwrap();
        // De fábrica: retiro = Z seguro del stock, plano de avance a 1 mm, tope 0, profundidad del maquinado.
        let (e, prof) = g.enlace_absoluto(0);
        assert_eq!((e.retiro, e.plano_avance, e.tope, e.despeje), (Some(g.stock.z_seguro), Some(Q64::UNO), Q64::CERO, None));
        assert_eq!(prof, Profundidad::Fija(Q64::de_entero(5)));
        // El retiro asociativo sigue al stock.
        g.stock.z_seguro = Q64::de_entero(15);
        assert_eq!(g.enlace_absoluto(0).0.retiro, Some(Q64::de_entero(15)));
        // Tope −2 incremental, despeje +30 desde el tope, profundidad absoluta Z −9 (baja 7 desde el tope).
        let o = g.op_mut(0).unwrap();
        o.enlace.tope = Altura { valor: Q64::de_entero(-2), modo: ModoAltura::Absoluto };
        o.enlace.despeje = Some(Altura { valor: Q64::de_entero(30), modo: ModoAltura::Incremental });
        o.enlace.retiro = Altura { valor: Q64::de_entero(3), modo: ModoAltura::Incremental };
        o.enlace.profundidad = Altura { valor: Q64::de_entero(-9), modo: ModoAltura::Absoluto };
        let (e, prof) = g.enlace_absoluto(0);
        assert_eq!((e.tope, e.retiro, e.plano_avance, e.despeje), (Q64::de_entero(-2), Some(Q64::UNO), Some(-Q64::UNO), Some(Q64::de_entero(28))));
        assert_eq!(prof, Profundidad::Fija(Q64::de_entero(7)));
        // El proceso lleva esas alturas; un plano de avance que no queda abajo del retiro no se usa.
        let p = g.a_proceso(material());
        assert_eq!(p.operaciones.iter().next().unwrap().enlace.tope, Q64::de_entero(-2));
        g.op_mut(0).unwrap().enlace.plano_avance = Altura { valor: Q64::de_entero(9), modo: ModoAltura::Incremental };
        assert_eq!(g.enlace_absoluto(0).0.plano_avance, None);
    }

    #[test]
    fn se_escribe_y_se_lee_igual() {
        let b = Biblioteca::de_fabrica();
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Router, Proceso::default().setup);
        g.sincronizar(&[fuente(3, 1, "CORTE 5", Mecanizado::Vaciado(Q64::de_fraccion(25, 4)), 0, &b), fuente(3, 0, "PIEZA", Mecanizado::Exterior, 0, &b)], &b).unwrap();
        g.nuevo_grupo("Exterior").unwrap();
        let o = g.op_mut(1).unwrap();
        o.grupo = 1;
        o.comentario = TextoFijo::de("Contorno con puentes");
        o.enlace.despeje = Some(Altura { valor: Q64::de_entero(50), modo: ModoAltura::Absoluto });
        o.visible = false;
        o.op.refrigerante = Refrigerante::Niebla;
        o.firma = 0xDEAD_BEEF_0123_4567;
        g.archivos.nombre_nc = TextoFijo::de("tapa 3");
        g.archivos.ciclos_fijos = false;
        g.nombre_maquina = TextoFijo::de("Router con perforado");
        {
            let o = g.op_mut(1).unwrap();
            o.tipo_manual = true;
            o.op.tipo = TipoOperacion::FresadoRosca;
            o.op.agujeros = cam_biblioteca::agujeros::ParamAgujeros { diametro: Q64::de_entero(12), paso_radial: Q64::UNO, paso_helice: Q64::de_fraccion(7, 4), pasadas_rosca: 2, rosca_exterior: true, rosca_izquierda: false, tensor: true };
            o.op.grabado_ancho = Q64::de_fraccion(1, 2);
        }
        let b2 = Biblioteca::de_fabrica();
        let ip = g.agregar_planeado(&b2).unwrap();
        g.op_mut(ip).unwrap().op.planeado = cam_biblioteca::proceso::ParamPlaneado { paso: Q64::de_entero(4), sobrepaso: Q64::de_entero(2), extension: Q64::de_entero(5), un_sentido: true };
        g.op_mut(0).unwrap().op.cajera = cam_biblioteca::proceso::ParamCajera {
            sobremetal_pared: Q64::de_fraccion(1, 5),
            sobremetal_piso: Q64::de_fraccion(1, 2),
            paso_z: Q64::UNO,
            pasadas_z_acabado: 1,
            paso_z_acabado: Q64::de_fraccion(1, 4),
            opciones: cam_biblioteca::generador::OpcionesVaciado { estrategia: cam_biblioteca::generador::EstrategiaCajera::Espiral, de_adentro: false, paso: Q64::de_entero(2), acabados: 3, separacion_acabado: Q64::de_fraccion(1, 2), acabado_solo_al_fondo: true, helice: Q64::de_entero(2), remecanizar: Q64::de_entero(10), solape_abierta: Q64::UNO, angulo: Q64::de_fraccion(45, 2) },
        };
        g.op_mut(1).unwrap().op.contorno = ParamContorno { sobremetal_pared: Q64::de_fraccion(1, 5), sobremetal_piso: Q64::UNO, pasadas_desbaste: 3, separacion_desbaste: Q64::de_entero(2), pasadas_acabado: 2, separacion_acabado: Q64::de_fraccion(1, 4), acabado_solo_al_fondo: true, paso_z: Q64::de_fraccion(3, 2), pasadas_z_acabado: 2, paso_z_acabado: Q64::de_fraccion(1, 10), entrada_salida: cam_biblioteca::generador::EntradaSalida { entrada: cam_biblioteca::generador::Guia { largo_recta: Q64::de_entero(4), perpendicular: true, radio_arco: Q64::de_entero(3), barrido_arco: Q64::de_entero(90) }, salida: cam_biblioteca::generador::Guia::NINGUNA, solape: Q64::de_fraccion(1, 2) }, compensacion: cam_biblioteca::generador::TipoCompensacion::DesgasteInverso, esquinas: cam_biblioteca::generador::Esquinas::Ninguna, chaflan: Some(cam_biblioteca::proceso::Chaflan { ancho: Q64::UNO, punta: Q64::de_fraccion(1, 4) }), perfil: None };
        {
            let o = g.op_mut(1).unwrap();
            o.agujeros.de = Some(OrigenOp::Capa(Nombre::nuevo("AGUJEROS")));
            for k in 0..20u32 {
                assert!(o.agujeros.alternar(k.wrapping_mul(0x1234_5677)));
            }
            assert!(o.agujeros.alternar(0x1234_5677), "un segundo alternar lo saca");
            assert_eq!(o.agujeros.n, 19);
        }
        {
            let o = g.op_mut(0).unwrap();
            o.op.tipo = TipoOperacion::Perforado;
            o.op.perforado = Perforado { ciclo: cam_biblioteca::proceso::CicloPerforado::Roscado, picoteo: Q64::UNO, espera: Q64::MEDIO, retorno_r: true, orden: cam_biblioteca::proceso::OrdenPuntos::ZigzagY, comp_punta: true, chaflan: Q64::de_fraccion(3, 4) };
        }
        g.herramientas.programa = 4321;
        g.stock.origen = Origen::Centro;
        g.stock.sobrepasada = Q64::de_fraccion(3, 4);
        g.stock.sujecion = cam_biblioteca::sujecion::Sujecion { cantidad: 4, alto: Q64::de_fraccion(25, 2), ..cam_biblioteca::sujecion::Sujecion::BRIDAS };
        g.insercion = 1;
        g.grupo_nuevo_al_final().unwrap();
        g.borrar(0);
        let pieza_extra = fuente(4, 9, "OTRA", Mecanizado::Exterior, 0, &b);
        g.sincronizar(&[g_fuente_dummy(&b), pieza_extra], &b).unwrap();
        let ultima = g.ops().len() - 1;
        g.borrar(1 << ultima);
        let mut t = std::vec::Vec::new();
        g.escribir(|l| t.extend_from_slice(l));
        let texto = std::string::String::from_utf8(t).unwrap();
        let leido = GrupoMaquina::leer(&texto).unwrap_or_else(|e| panic!("{e:?}\n{texto}"));
        assert_eq!(leido, g, "{texto}");
        assert!(texto.contains("stock.sujecion = bridas\nstock.sujecion.alto = 12.5\n") && texto.contains("stock.sujecion.cantidad = 4\n"), "{texto}");
        // Un error dice la línea.
        let malo = texto.replace("tipo = vaciado", "tipo = taladrar");
        let e = GrupoMaquina::leer(&malo).unwrap_err();
        assert_eq!(e.motivo, "tipo de operación desconocido");
        assert_eq!(malo.lines().nth(e.linea as usize - 1).unwrap().trim(), "tipo = taladrar");
        // Un archivo de antes de las fichas de máquina no trae su nombre: el de la clase.
        let viejo: std::string::String = texto.lines().filter(|l| !l.starts_with("maquina.nombre")).map(|l| std::format!("{l}\n")).collect();
        assert_eq!(GrupoMaquina::leer(&viejo).unwrap().nombre_maquina.como_str(), "Router");
    }
}
