//! **Git en el IDE:** el estado del proyecto que da el programa `git` instalado (como la
//! terminal usa el intérprete de órdenes: el IDE no lleva git adentro).
//!
//! `main` corre [`ORDEN_ESTADO`] en la carpeta del proyecto y pasa lo que sale a
//! [`Git::recibir`]; al terminar, [`Git::terminado`]. Lo que sale es:
//!
//! - una línea con el prefijo del proyecto dentro del repositorio (`apps/ide/`, o vacía si el
//!   proyecto es la raíz), de `git rev-parse --show-prefix`;
//! - los registros de `git status --porcelain=v2 --branch -z --ignored=matching`, cada uno
//!   terminado en un cero: la rama, cuánto falta subir y bajar, y un registro por archivo.
//!
//! La memoria la da `main` ([`BYTES_GIT`]): una mitad recibe la salida nueva mientras la otra
//! sigue valiendo, y al terminar se cambian. Si la salida no entra, se usa lo que entró (sin el
//! último registro cortado) y se dice ([`Git::cortado`]).

/// La memoria para la salida de git (las dos mitades).
pub const BYTES_GIT: usize = 1 << 20;
/// Cada cuánto se vuelve a mirar el estado, aunque nadie lo pida (lo que se hace en la terminal
/// también cuenta).
pub const PERIODO_GIT_NS: u64 = 3_000_000_000;

/// La orden para `/bin/sh -c`; la carpeta va como `$1` (sin armar órdenes con su texto).
/// `--no-optional-locks`: mirar no traba el índice si a la vez se usa git en la terminal.
pub const ORDEN_ESTADO: &[u8] = b"cd -- \"$1\" && git rev-parse --show-prefix && exec git --no-optional-locks status --porcelain=v2 --branch -z --ignored=matching\0";

/// Lo que va antes de cada orden del menú: git nunca pregunta nada (no hay a quién: la consola
/// de atrás no tiene el teclado; si preguntara, esperaría para siempre), y `g` es git con la
/// clave del remoto, si la hay, en la variable `IDE_CLAVE` (que no se guarda en ningún lado: un
/// ayudante de credenciales de una sola vez la lee de ahí).
macro_rules! previo {
    () => {
        "export GIT_TERMINAL_PROMPT=0 GIT_SSH_COMMAND='ssh -o BatchMode=yes'; \
         g() { if [ -n \"$IDE_CLAVE\" ]; then git -c credential.helper= -c \"credential.helper=!f() { echo username=x-access-token; echo password=\\$IDE_CLAVE; }; f\" \"$@\"; else git \"$@\"; fi; }; \
         cd -- \"$1\" && "
    };
}

/// Una orden de git que se pide desde el menú. `main` la corre con `/bin/sh -c` en la carpeta
/// del proyecto (`$1`), con el texto de la tarea (el mensaje del commit) en `$2`, la clave en
/// la variable `IDE_CLAVE`, y los errores en la salida.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Tarea {
    /// `git init`, y un `.gitignore` con `/target` si es un proyecto de cargo que no tiene.
    Iniciar,
    /// `git commit` con el mensaje; con `todo`, antes `git add -A`.
    Confirmar { todo: bool },
    /// `git push` (la primera vez, a `origin` con el mismo nombre de rama).
    Subir,
    /// `git pull --ff-only` (solo si no hay que unir nada a mano).
    Bajar,
}

impl Tarea {
    /// La orden (terminada en 0).
    pub const fn orden(self) -> &'static [u8] {
        match self {
            Tarea::Iniciar => concat!(previo!(), "git init -q && { [ -e .gitignore ] || [ ! -e Cargo.toml ] || printf '/target\\n' > .gitignore; }\0").as_bytes(),
            Tarea::Confirmar { todo: true } => concat!(previo!(), "git add -A && git commit -q -m \"$2\"\0").as_bytes(),
            Tarea::Confirmar { todo: false } => concat!(previo!(), "git commit -q -m \"$2\"\0").as_bytes(),
            Tarea::Subir => concat!(previo!(), "if git rev-parse --abbrev-ref '@{u}' >/dev/null 2>&1; then g push -q; else g push -q -u origin HEAD; fi\0").as_bytes(),
            Tarea::Bajar => concat!(previo!(), "g pull -q --ff-only\0").as_bytes(),
        }
    }

    /// Lo que se dice si salió bien.
    pub const fn hecho(self) -> &'static str {
        match self {
            Tarea::Iniciar => "Repositorio iniciado",
            Tarea::Confirmar { .. } => "Cambios confirmados (commit)",
            Tarea::Subir => "Subido (push)",
            Tarea::Bajar => "Bajado (pull)",
        }
    }

    /// Lo que se dice si falló (después va la línea de git que dice por qué).
    pub const fn fallo(self) -> &'static str {
        match self {
            Tarea::Iniciar => "No se pudo iniciar el repositorio",
            Tarea::Confirmar { .. } => "No se pudo confirmar",
            Tarea::Subir => "No se pudo subir",
            Tarea::Bajar => "No se pudo bajar",
        }
    }
}

/// La línea que dice por qué falló una orden: la última que nombra un error (`fatal:`,
/// `error:`…), o si no la última que no está vacía. Sin el prefijo de git.
pub fn por_que(salida: &[u8]) -> &[u8] {
    let lineas = || salida.split(|&c| c == b'\n' || c == b'\r').map(|l| l.trim_ascii()).filter(|l| !l.is_empty());
    let es_error = |l: &&[u8]| [&b"fatal:"[..], b"error:", b"remote:"].iter().any(|p| l.starts_with(p));
    let l = lineas().filter(es_error).last().or_else(|| lineas().last()).unwrap_or(b"");
    let l = [&b"fatal: "[..], b"error: "].iter().find_map(|p| l.strip_prefix(*p)).unwrap_or(l);
    l
}

/// El estado de un archivo o carpeta.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EstadoArchivo {
    /// Cambió (en el índice o en la carpeta).
    Cambiado,
    /// Nuevo, todavía sin seguir.
    SinSeguir,
    /// Agregado al índice.
    Agregado,
    /// Borrado.
    Borrado,
    /// Renombrado (se ve con el nombre nuevo).
    Renombrado,
    /// Con conflicto (a medio unir).
    Conflicto,
    /// Ignorado (`.gitignore`).
    Ignorado,
}

impl EstadoArchivo {
    /// La letra que se ve en el explorador.
    pub const fn letra(self) -> char {
        match self {
            EstadoArchivo::Cambiado => 'M',
            EstadoArchivo::SinSeguir => 'U',
            EstadoArchivo::Agregado => 'A',
            EstadoArchivo::Borrado => 'D',
            EstadoArchivo::Renombrado => 'R',
            EstadoArchivo::Conflicto => '!',
            EstadoArchivo::Ignorado => '\0',
        }
    }

    /// Cuánto pesa para la carpeta que lo contiene (la carpeta toma el color del más pesado).
    pub const fn peso(self) -> u8 {
        match self {
            EstadoArchivo::Ignorado => 0,
            EstadoArchivo::SinSeguir | EstadoArchivo::Agregado | EstadoArchivo::Renombrado => 1,
            EstadoArchivo::Borrado => 2,
            EstadoArchivo::Cambiado => 3,
            EstadoArchivo::Conflicto => 4,
        }
    }

    /// El estado de un registro `1`/`2` por sus dos letras (índice, carpeta).
    fn de_xy(x: u8, y: u8) -> EstadoArchivo {
        let alguna = |c: u8| x == c || y == c;
        if alguna(b'A') {
            EstadoArchivo::Agregado
        } else if alguna(b'R') {
            EstadoArchivo::Renombrado
        } else if alguna(b'D') {
            EstadoArchivo::Borrado
        } else {
            EstadoArchivo::Cambiado
        }
    }
}

/// El estado de git del proyecto.
pub struct Git {
    /// Las dos mitades: `[0..BYTES_GIT/2)` y `[BYTES_GIT/2..)`.
    memoria: &'static mut [u8],
    /// La mitad que vale (0 o 1) y cuánto tiene; la otra recibe.
    vigente: usize,
    n_vigente: usize,
    n_nueva: usize,
    cortado_nuevo: bool,
    /// La salida vigente no entró entera.
    pub cortado: bool,
    /// El proyecto está en un repositorio.
    pub es_repo: bool,
    /// La rama (vacía: sin rama, por ejemplo con un commit suelto).
    rama: [u8; 96],
    n_rama: usize,
    /// Commits por subir y por bajar respecto de la rama remota.
    pub adelante: u32,
    pub atras: u32,
    /// Una huella de la salida vigente (para no remarcar si no cambió nada).
    huella: u64,
}

impl Git {
    pub fn nuevo(memoria: &'static mut [u8]) -> Git {
        Git { memoria, vigente: 0, n_vigente: 0, n_nueva: 0, cortado_nuevo: false, cortado: false, es_repo: false, rama: [0; 96], n_rama: 0, adelante: 0, atras: 0, huella: 0 }
    }

    fn mitad(&self) -> usize {
        self.memoria.len() / 2
    }

    /// Empieza a recibir una salida nueva (la vigente sigue valiendo hasta [`terminado`]).
    pub fn empezar(&mut self) {
        self.n_nueva = 0;
        self.cortado_nuevo = false;
    }

    /// Un pedazo de la salida nueva.
    pub fn recibir(&mut self, datos: &[u8]) {
        let m = self.mitad();
        let base = (1 - self.vigente) * m;
        let entra = datos.len().min(m - self.n_nueva);
        self.memoria[base + self.n_nueva..base + self.n_nueva + entra].copy_from_slice(&datos[..entra]);
        self.n_nueva += entra;
        if entra < datos.len() {
            self.cortado_nuevo = true;
        }
    }

    /// Terminó la orden: `ok` si salió bien (si no, el proyecto no está en un repositorio, o no
    /// hay git). Devuelve `true` si cambió algo (hay que volver a marcar).
    pub fn terminado(&mut self, ok: bool) -> bool {
        if !ok {
            let cambio = self.es_repo;
            self.es_repo = false;
            self.n_vigente = 0;
            self.n_rama = 0;
            self.huella = 0;
            return cambio;
        }
        self.vigente = 1 - self.vigente;
        self.n_vigente = self.n_nueva;
        self.cortado = self.cortado_nuevo;
        // Cortado: sin el último registro a medias.
        if self.cortado {
            let v = self.salida();
            self.n_vigente = v.iter().rposition(|&c| c == 0).map_or(0, |i| i + 1);
        }
        let huella = fnv(self.salida());
        let cambio = !self.es_repo || huella != self.huella;
        self.es_repo = true;
        self.huella = huella;
        self.leer_cabecera();
        cambio
    }

    /// La salida vigente entera.
    fn salida(&self) -> &[u8] {
        let base = self.vigente * self.mitad();
        &self.memoria[base..base + self.n_vigente]
    }

    /// El prefijo del proyecto dentro del repositorio y los registros.
    fn partes(&self) -> (&[u8], &[u8]) {
        let s = self.salida();
        match s.iter().position(|&c| c == b'\n') {
            Some(i) => (&s[..i], &s[i + 1..]),
            None => (&[], &[]),
        }
    }

    fn leer_cabecera(&mut self) {
        self.n_rama = 0;
        self.adelante = 0;
        self.atras = 0;
        let (mut rama, mut ab) = ([0u8; 96], (0u32, 0u32));
        let mut n_rama = 0;
        for r in self.partes().1.split(|&c| c == 0) {
            if let Some(h) = r.strip_prefix(b"# branch.head ") {
                if h != b"(detached)" {
                    n_rama = h.len().min(rama.len());
                    rama[..n_rama].copy_from_slice(&h[..n_rama]);
                }
            } else if let Some(v) = r.strip_prefix(b"# branch.ab ") {
                let mut it = v.split(|&c| c == b' ');
                ab.0 = it.next().and_then(|x| x.strip_prefix(b"+")).map_or(0, numero);
                ab.1 = it.next().and_then(|x| x.strip_prefix(b"-")).map_or(0, numero);
            } else if !r.starts_with(b"#") {
                break; // las cabeceras van primero
            }
        }
        self.rama = rama;
        self.n_rama = n_rama;
        (self.adelante, self.atras) = ab;
    }

    /// La rama (vacía si no hay).
    pub fn rama(&self) -> &[u8] {
        &self.rama[..self.n_rama]
    }

    /// Cada archivo con estado, con su ruta relativa al proyecto (las carpetas terminan en
    /// `/`). Los de fuera del proyecto (si es una subcarpeta del repositorio) no se cuentan.
    pub fn recorrer(&self, mut f: impl FnMut(&[u8], EstadoArchivo)) {
        if !self.es_repo {
            return;
        }
        let (prefijo, registros) = self.partes();
        let mut saltar = false;
        for r in registros.split(|&c| c == 0) {
            // El registro que sigue a uno «2» es el nombre viejo.
            if core::mem::take(&mut saltar) {
                continue;
            }
            let (ruta, estado) = match r.first() {
                Some(b'1') => (campo(r, 8), r.get(2..4).map(|xy| EstadoArchivo::de_xy(xy[0], xy[1]))),
                Some(b'2') => {
                    saltar = true;
                    (campo(r, 9), r.get(2..4).map(|xy| EstadoArchivo::de_xy(xy[0], xy[1])))
                }
                Some(b'u') => (campo(r, 10), Some(EstadoArchivo::Conflicto)),
                Some(b'?') => (r.get(2..), Some(EstadoArchivo::SinSeguir)),
                Some(b'!') => (r.get(2..), Some(EstadoArchivo::Ignorado)),
                _ => continue,
            };
            if let (Some(ruta), Some(estado)) = (ruta, estado) {
                if let Some(rel) = ruta.strip_prefix(prefijo).filter(|r| !r.is_empty()) {
                    f(rel, estado);
                }
            }
        }
    }
}

/// Lo que sigue a los primeros `n` espacios (el último campo: la ruta, que puede tener
/// espacios).
fn campo(r: &[u8], n: usize) -> Option<&[u8]> {
    let mut i = 0;
    for _ in 0..n {
        i += r.get(i..)?.iter().position(|&c| c == b' ')? + 1;
    }
    r.get(i..)
}

fn numero(b: &[u8]) -> u32 {
    b.iter().take_while(|c| c.is_ascii_digit()).fold(0u32, |a, &c| a.saturating_mul(10).saturating_add((c - b'0') as u32))
}

/// FNV-1a de 64 bits.
fn fnv(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &c| (h ^ c as u64).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn git() -> Git {
        Git::nuevo(Vec::leak(vec![0u8; 1024]))
    }

    const SALIDA: &[u8] = b"apps/ide/\n# branch.oid 32d75c5\0# branch.head master\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
1 .M N... 100644 100644 100644 aaa bbb apps/ide/src/lib.rs\0\
1 A. N... 000000 100644 100644 000 ccc apps/ide/src/git.rs\0\
2 R. N... 100644 100644 100644 ddd eee R100 apps/ide/src/con espacio.rs\0apps/ide/src/viejo.rs\0\
u UU N... 100644 100644 100644 100644 f1 f2 f3 apps/ide/Cargo.toml\0\
1 .D N... 100644 100644 000000 ggg hhh apps/cam/otro.rs\0\
? apps/ide/nuevo/\0\
! apps/ide/target/\0";

    #[test]
    fn lee_la_rama_y_los_estados_del_proyecto() {
        let mut g = git();
        g.empezar();
        g.recibir(&SALIDA[..40]);
        g.recibir(&SALIDA[40..]);
        assert!(g.terminado(true), "la primera vez cambia");
        assert_eq!((g.rama(), g.adelante, g.atras, g.cortado), (&b"master"[..], 2, 1, false));
        let mut vistos = Vec::new();
        g.recorrer(|r, e| vistos.push((std::string::String::from_utf8(r.to_vec()).unwrap(), e)));
        use EstadoArchivo::*;
        let esperado = [("src/lib.rs", Cambiado), ("src/git.rs", Agregado), ("src/con espacio.rs", Renombrado), ("Cargo.toml", Conflicto), ("nuevo/", SinSeguir), ("target/", Ignorado)];
        assert_eq!(vistos.len(), esperado.len(), "{vistos:?}");
        for ((r, e), (r2, e2)) in vistos.iter().zip(esperado) {
            assert_eq!((r.as_str(), *e), (r2, e2));
        }
        // Lo mismo otra vez: no cambió nada.
        g.empezar();
        g.recibir(SALIDA);
        assert!(!g.terminado(true));
        // Fuera de un repositorio.
        g.empezar();
        assert!(g.terminado(false));
        assert!(!g.es_repo && g.rama().is_empty());
        let mut n = 0;
        g.recorrer(|_, _| n += 1);
        assert_eq!(n, 0);
    }

    #[test]
    fn la_salida_que_no_entra_se_corta_en_un_registro_entero() {
        let mut g = Git::nuevo(Vec::leak(vec![0u8; 2 * 230]));
        g.empezar();
        g.recibir(SALIDA);
        g.terminado(true);
        assert!(g.cortado);
        let mut rutas = Vec::new();
        g.recorrer(|r, _| rutas.push(r.to_vec()));
        assert!(!rutas.is_empty());
        assert!(rutas.iter().all(|r| r == b"src/lib.rs" || r == b"src/git.rs"), "{rutas:?}");
    }

    #[test]
    fn la_raiz_del_repositorio_y_la_rama_suelta() {
        let mut g = git();
        g.empezar();
        g.recibir(b"\n# branch.oid abc\0# branch.head (detached)\0? notas.txt\0");
        g.terminado(true);
        assert!(g.rama().is_empty());
        let mut v = Vec::new();
        g.recorrer(|r, e| v.push((r.to_vec(), e)));
        assert_eq!(v, [(b"notas.txt".to_vec(), EstadoArchivo::SinSeguir)]);
    }

    #[test]
    fn por_que_fallo() {
        assert_eq!(por_que(b"algo\nfatal: could not read Username\n"), b"could not read Username");
        assert_eq!(por_que(b"error: src refspec main\nerror: failed to push\n"), b"failed to push");
        assert_eq!(por_que(b"Author identity unknown\n\n  git config --global user.email\n\n"), b"git config --global user.email");
        assert_eq!(por_que(b""), b"");
    }

    /// La clave llega a git por el ayudante (sin pasar por los argumentos), y sin clave git no
    /// pregunta: falla enseguida.
    #[test]
    fn la_clave_llega_por_el_ayudante_y_git_nunca_pregunta() {
        let correr = |orden: &str, clave: &str| {
            std::process::Command::new("/bin/sh")
                .args(["-c", orden, "ide-git", "/"])
                .env("IDE_CLAVE", clave)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap()
        };
        let orden = concat!(previo!(), "printf 'protocol=https\\nhost=ejemplo.org\\n\\n' | g credential fill");
        let r = correr(orden, "la clave; con espacios y $signos");
        let salida = std::string::String::from_utf8(r.stdout).unwrap();
        assert!(salida.contains("username=x-access-token\n"), "{salida}");
        assert!(salida.contains("password=la clave; con espacios y $signos\n"), "{salida}");
        // Sin clave: git no pregunta (no hay terminal a quién); falla y lo dice.
        let t0 = std::time::Instant::now();
        let r = correr(orden, "");
        assert!(!r.status.success());
        assert!(t0.elapsed().as_secs() < 10);
        let e = std::string::String::from_utf8(r.stderr).unwrap();
        assert!(e.contains("terminal prompts disabled") || e.contains("could not read"), "{e}");
    }
}
