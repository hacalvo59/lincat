//! El árbol del explorador: un widget del catálogo (`arbol`), declarado en [`EXPLORADOR`]. Los
//! nodos son del IDE (el `Arbol` con la memoria que da `main`: qué hay en cada carpeta, cómo se
//! llama, su marca de git); el tensor guarda solo las filas que se ven, con su nivel, y el estado
//! (la elegida, el puntero, lo apretado, el arrastre, desde cuál se ve, el foco). Antes de cada
//! vuelta y de cada dibujo se le vuelven a dar las filas, leídas de los nodos.
//!
//! Se abre con un clic (como en los exploradores de proyectos): la carpeta se abre o se cierra
//! (lo pide el árbol y lo hace el IDE en sus nodos), el archivo se abre en el editor. El clic
//! derecho pide el menú, con el nodo de debajo si hay.

use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{Icono, Paleta};
use rustgraph_catalogo::{aviso, widget};
use rustgraph_interfaz::capas::Renglones;
use rustgraph_interfaz::{AccionArbol, Arbol, Marca};
use rustgraph_logica::arbol::{FilaArbol, MAX_FILAS, MAX_NIVEL};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Relaciones, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_teclado::{codigo, Teclado};

/// Donde se declara: un lugar cualquiera; al usarlo pasa al de verdad.
const LUGAR: [Q64; 4] = [Q64(0), Q64(0), Q64(260 << 64), Q64(480 << 64)];

/// El árbol del explorador.
pub static EXPLORADOR: Relaciones<1, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::ARBOL, "Proyecto", Lugar::En(LUGAR), "elegir"));
    declarar(r.al(aviso::ABRIR, "abrir"));
    declarar(r.al(aviso::ALTERNAR, "alternar"));
    declarar(r.al(aviso::MOVIDO, "movido"));
    declarar(r.al(aviso::AFUERA, "afuera"));
    declarar(r.al(aviso::MENU, "menu"));
    declarar(r.un_clic());
    r
};

const FUNCIONES: [&str; 6] = ["elegir", "abrir", "alternar", "movido", "afuera", "menu"];

/// El árbol del catálogo y qué nodo hay en cada fila que se ve.
pub struct Explorador {
    d: Director<'static, [TensorWidget; 1], 1, 0>,
    nodos: [u16; MAX_FILAS],
    n: usize,
    /// Había más filas abiertas de las que entran (o alguna muy honda): se ven las primeras.
    sobran: bool,
    /// Ya se avisó que sobran (se avisa una vez, hasta que vuelvan a entrar).
    avisado: bool,
    lugar: Rect,
    /// La hora del último dibujo (el doble clic se mide con ella).
    ahora: u64,
}

impl Explorador {
    /// Carga la tabla. Si no carga es una falla del programa (la tabla es fija): lo dice y para.
    pub fn nuevo() -> Explorador {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &[], textos: &[], paneles: &[], pantalla: [LUGAR[2], LUGAR[3]] };
        let d = match Director::cargar(&EXPLORADOR, &app, [TensorWidget::nuevo()]) {
            Ok(d) => d,
            // La tabla es fija y la prueban las pruebas: si falla acá es una falla del IDE.
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el explorador no se pudo cargar: {t}")
            }
        };
        Explorador { d, nodos: [0; MAX_FILAS], n: 0, sobran: false, avisado: false, lugar: Rect::new(0, 0, 260, 480), ahora: 0 }
    }

    /// ¿Había más filas abiertas de las que entran? (Se ven las primeras: hay que cerrar alguna
    /// carpeta.)
    pub const fn sobran(&self) -> bool {
        self.sobran
    }

    /// `true` una vez, cuando empiezan a sobrar filas: el IDE lo avisa.
    pub fn hay_que_avisar(&mut self) -> bool {
        let si = self.sobran && !self.avisado;
        self.avisado = self.sobran;
        si
    }

    /// Le pasa el suceso, con el árbol en `area` y el foco del IDE (`foco`: el explorador tiene
    /// el teclado). Tab no le llega: es del IDE. Dice qué pidió; si fue abrir o cerrar una
    /// carpeta, en los nodos ya quedó hecho (el IDE la llena si hace falta).
    pub fn procesar(&mut self, m: &mut Arbol, ev: &Evento, area: Rect, puntero: Point2D, teclado: &Teclado, foco: bool) -> Option<AccionArbol> {
        if matches!(ev, Evento::TeclaPresionada(codigo::TAB) | Evento::TeclaLiberada(_)) {
            return None;
        }
        self.acomodar(area);
        self.sincronizar(m);
        self.poner_foco(foco);
        let s = self.d.vuelta(&Entrada::de_evento(ev, puntero).con_teclado(*teclado).en_momento(self.ahora), 0);
        // Con los nodos de las filas de antes de la vuelta.
        let de_fila = |k: Option<usize>| k.filter(|&k| k < self.n).map(|k| self.nodos[k]);
        let accion = s.funciones().first().and_then(|&f| match f {
            0 => de_fila(self.d.elegido(0)).map(AccionArbol::Elegir),
            1 => de_fila(self.d.elegido(0)).map(AccionArbol::Abrir),
            2 => de_fila(self.d.pedido(0)).map(AccionArbol::Alternar),
            3 => match (de_fila(self.d.movido_de(0)), de_fila(self.d.pedido(0))) {
                (Some(nodo), Some(sobre)) => Some(AccionArbol::Soltar { nodo, sobre }),
                _ => None,
            },
            4 => {
                let (x, y) = self.d.soltado_en(0)?;
                de_fila(self.d.movido_de(0)).map(|nodo| AccionArbol::SoltarFuera { nodo, punto: Point2D::new(x as i32, y as i32) })
            }
            _ => Some(AccionArbol::Menu { nodo: de_fila(self.d.pedido(0)), punto: puntero }),
        });
        // Los nodos: lo elegido, y la carpeta que se abre o se cierra.
        if let Some(x) = de_fila(self.d.elegido(0)) {
            m.elegir(x);
        }
        if let Some(AccionArbol::Alternar(x)) = accion {
            m.alternar(x);
        }
        self.sincronizar(m);
        accion
    }

    /// Lo dibuja en `area`, con el foco del IDE. `ahora`: la hora (para el doble clic).
    pub fn dibujar(&mut self, m: &Arbol, s: &Surface, p: &Paleta, area: Rect, ahora: u64, foco: bool) {
        self.ahora = ahora;
        self.acomodar(area);
        self.sincronizar(m);
        self.poner_foco(foco);
        rustgraph_interfaz::capas::dibujar_todos_con(s, p, &self.d, &[], &DelArbol { m, nodos: &self.nodos[..self.n] });
    }

    /// Le da al director las filas que se ven, leídas de los nodos, con la elegida.
    fn sincronizar(&mut self, m: &Arbol) {
        let mut filas = [FilaArbol::nueva(0, false, false); MAX_FILAS];
        let (mut n, mut sobran) = (0, false);
        let nodos = &mut self.nodos;
        m.filas(|_, x, nivel| {
            if n == MAX_FILAS || nivel > MAX_NIVEL as u32 {
                sobran = true;
                return n < MAX_FILAS;
            }
            let Some(nd) = m.nodo(x) else { return true };
            filas[n] = FilaArbol::nueva(nivel as u8, nd.carpeta, nd.abierto);
            nodos[n] = x;
            n += 1;
            true
        });
        self.n = n;
        self.sobran = sobran;
        let elegida = m.elegido().and_then(|x| self.nodos[..n].iter().position(|&y| y == x));
        // Son a lo sumo MAX_FILAS, ninguna más honda que MAX_NIVEL, y el widget es un árbol: no
        // puede fallar.
        let r = self.d.poner_filas(0, &filas[..n], elegida);
        debug_assert!(r.is_ok(), "las filas entran en el árbol");
    }

    fn poner_foco(&mut self, foco: bool) {
        if foco {
            let _ = self.d.enfocar(0);
        } else {
            self.d.sin_foco();
        }
    }

    /// Si cambió su lugar (se movió un divisor), pasa al nuevo.
    fn acomodar(&mut self, area: Rect) {
        if area == self.lugar {
            return;
        }
        let q = |v: i64| Q64::de_entero(v);
        if self.d.poner_lugar(0, [q(area.x as i64), q(area.y as i64), q(area.w as i64), q(area.h as i64)]).is_ok() {
            self.lugar = area;
        }
    }
}

impl Default for Explorador {
    fn default() -> Self {
        Self::nuevo()
    }
}

/// Lo que se dibuja de cada fila: el nombre, el ícono y la marca de su nodo.
struct DelArbol<'a, 'b> {
    m: &'a Arbol<'b>,
    nodos: &'a [u16],
}

impl Renglones for DelArbol<'_, '_> {
    fn texto(&self, _e: u8, k: usize) -> &str {
        self.nodos.get(k).map_or("", |&x| core::str::from_utf8(self.m.texto(x)).unwrap_or("?"))
    }
    fn icono(&self, _e: u8, k: usize) -> Option<Icono> {
        let x = *self.nodos.get(k)?;
        let carpeta = self.m.nodo(x)?.carpeta;
        self.m.icono_de.and_then(|f| f(self.m.texto(x), carpeta))
    }
    fn marca(&self, _e: u8, k: usize) -> Marca {
        self.nodos.get(k).and_then(|&x| self.m.nodo(x)).map_or(Marca::NINGUNA, |nd| nd.marca)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_interfaz::arbol::ALTO_FILA as ALTO_FILA_ARBOL;
    use rustgraph_interfaz::NODO_VACIO;
    use rustgraph_teclado::Distribucion;
    extern crate std;

    const AREA: Rect = Rect::new(10, 10, 200, 6 * ALTO_FILA_ARBOL as u32);
    const T: u64 = 1_000_000_000;

    /// proyecto/ (src/ (main.rs, lib.rs, sub/ (x.rs)), docs/ (a.md), Cargo.toml, README.md) y
    /// seis notas; el proyecto abierto. Las mismas llamadas dan los mismos números.
    fn armar(a: &mut Arbol) {
        let p = a.agregar(None, b"proyecto", true, 0).unwrap();
        let src = a.agregar(Some(p), b"src", true, 0).unwrap();
        a.agregar(Some(src), b"main.rs", false, 0).unwrap();
        a.agregar(Some(src), b"lib.rs", false, 0).unwrap();
        let sub = a.agregar(Some(src), b"sub", true, 0).unwrap();
        a.agregar(Some(sub), b"x.rs", false, 0).unwrap();
        let docs = a.agregar(Some(p), b"docs", true, 0).unwrap();
        a.agregar(Some(docs), b"a.md", false, 0).unwrap();
        let cargo = a.agregar(Some(p), b"Cargo.toml", false, 0).unwrap();
        a.agregar(Some(p), b"README.md", false, 0).unwrap();
        for k in 1..=6 {
            a.agregar(None, std::format!("notas {k}").as_bytes(), false, 0).unwrap();
        }
        a.alternar(p);
        a.marcar(cargo, Marca { letra: 'M', color: None });
        a.icono_de = Some(crate::icono_archivo);
    }

    #[derive(Copy, Clone)]
    enum Paso {
        Mover(i32, i32),
        Clic(i32, i32, u64),
        Suelto(i32, i32),
        Derecho(i32, i32),
        Tecla(u32),
        Rueda(i32),
    }

    #[test]
    fn pide_lo_suyo_y_se_ve() {
        use AccionArbol::*;
        use Paso::*;
        let (ancho, alto) = (400u32, 200u32);
        let pintar = |p: &Paleta, f: &mut dyn FnMut(&Surface)| {
            let mut px = std::vec![0u32; (ancho * alto) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, ancho, alto), p.escritorio);
            f(&s);
            px
        };
        let pt = Point2D::new;
        // Fila k: y de 10 + 24·k (el medio, 22 + 24·k). Filas: 0 proyecto, 1 src, 2 docs,
        // 3 Cargo.toml, 4 README.md, 5 a 10 notas. El triángulo de nivel 1: x de 26 a 42.
        // Cada caso: los pasos, lo que se pide (en orden, sin los pasos que no piden nada) y
        // la elegida al final.
        let casos: &[(&str, &[Paso], &[AccionArbol], Option<u16>)] = &[
            ("quieto", &[], &[], None),
            ("puntero sobre src", &[Mover(100, 46)], &[], None),
            ("un clic abre src", &[Clic(100, 46, T), Suelto(100, 46)], &[Alternar(1)], Some(1)),
            (
                "un clic abre y cierra src",
                &[Clic(100, 46, T), Suelto(100, 46), Clic(100, 46, 2 * T), Suelto(100, 46)],
                &[Alternar(1), Alternar(1)],
                Some(1),
            ),
            ("el triángulo de src", &[Mover(30, 46), Clic(30, 46, T), Suelto(30, 46)], &[Alternar(1)], None),
            ("un clic abre Cargo.toml", &[Clic(100, 94, T), Suelto(100, 94)], &[Abrir(8)], Some(8)),
            (
                "con el foco: flechas",
                &[Clic(100, 22, T), Suelto(100, 22), Tecla(codigo::ABAJO), Tecla(codigo::DERECHA), Tecla(codigo::ABAJO)],
                &[Alternar(0), Elegir(10), Elegir(11)],
                Some(11),
            ),
            (
                "Fin la trae",
                &[Clic(100, 22, T), Suelto(100, 22), Clic(100, 22, 2 * T), Suelto(100, 22), Tecla(codigo::FIN)],
                &[Alternar(0), Alternar(0), Elegir(15)],
                Some(15),
            ),
            ("la rueda", &[Mover(100, 46), Rueda(-2)], &[], None),
            ("menú en Cargo.toml", &[Mover(100, 94), Derecho(100, 94)], &[Menu { nodo: Some(8), punto: pt(100, 94) }], Some(8)),
            (
                "menú en lo vacío",
                &[Mover(100, 150), Derecho(100, 150), Rueda(-9)],
                &[Menu { nodo: Some(10), punto: pt(100, 150) }],
                Some(10),
            ),
            ("arrastrando Cargo.toml sobre docs", &[Clic(100, 94, T), Mover(100, 70)], &[Abrir(8)], Some(8)),
            (
                "soltar Cargo.toml afuera",
                &[Clic(100, 94, T), Mover(300, 100), Suelto(300, 100)],
                &[Abrir(8), SoltarFuera { nodo: 8, punto: pt(300, 100) }],
                Some(8),
            ),
        ];
        let t = Teclado::nuevo(Distribucion::Us);
        for p in [Paleta::oscura(), Paleta::clara()] {
            let mut vistas = std::vec::Vec::new();
            for (caso, pasos, piden, elegida) in casos {
                let (mut n, mut tx) = (std::vec![NODO_VACIO; 32], std::vec![0u8; 512]);
                let mut m = Arbol::nuevo(&mut n, &mut tx);
                armar(&mut m);
                let mut x = Explorador::nuevo();
                let mut ahora = 0u64;
                let mut puntero = pt(0, 0);
                let mut foco = false;
                let mut pedidos = std::vec::Vec::new();
                for &paso in pasos.iter() {
                    if let Clic(_, _, ns) = paso {
                        ahora = ns;
                    }
                    pintar(&p, &mut |s| x.dibujar(&m, s, &p, AREA, ahora, foco));
                    let ev = match paso {
                        Mover(a, b) => Evento::MouseMove(pt(a, b)),
                        Clic(a, b, _) => Evento::MouseClick(pt(a, b)),
                        Suelto(a, b) => Evento::MouseSuelto(pt(a, b)),
                        Derecho(a, b) => Evento::MouseAuxClick(pt(a, b)),
                        Tecla(k) => Evento::TeclaPresionada(k),
                        Rueda(k) => Evento::Rueda(k),
                    };
                    if let Mover(a, b) | Clic(a, b, _) | Suelto(a, b) | Derecho(a, b) = paso {
                        puntero = pt(a, b);
                        if let Clic(..) | Derecho(..) = paso {
                            foco = AREA.contains(puntero);
                        }
                    }
                    if let Some(a) = x.procesar(&mut m, &ev, AREA, puntero, &t, foco) {
                        pedidos.push(a);
                    }
                }
                assert_eq!(&pedidos[..], *piden, "{caso}: lo que pide");
                assert_eq!(m.elegido(), *elegida, "{caso}: la elegida");
                vistas.push(pintar(&p, &mut |s| x.dibujar(&m, s, &p, AREA, ahora, foco)));
            }
            assert!(vistas[1] != vistas[0], "el puntero se ve");
            assert!(vistas[2] != vistas[1], "src abierta muestra sus archivos");
            assert!(vistas[8] != vistas[1], "la rueda baja la vista");
        }
    }

    #[test]
    fn tab_es_del_ide_y_avisa_si_sobran() {
        let (mut n, mut tx) = (std::vec![NODO_VACIO; 600], std::vec![0u8; 8000]);
        let mut m = Arbol::nuevo(&mut n, &mut tx);
        let t = Teclado::nuevo(Distribucion::Us);
        let mut x = Explorador::nuevo();
        let p = Point2D::new(50, 20);
        assert_eq!(x.procesar(&mut m, &Evento::TeclaPresionada(codigo::TAB), AREA, p, &t, true), None);
        assert!(!x.sobran() && !x.hay_que_avisar());
        for k in 0..MAX_FILAS + 3 {
            m.agregar(None, std::format!("n{k}").as_bytes(), false, 0).unwrap();
        }
        x.procesar(&mut m, &Evento::MouseMove(p), AREA, p, &t, false);
        assert!(x.sobran(), "más filas de las que entran: lo dice");
        assert!(x.hay_que_avisar() && !x.hay_que_avisar(), "se avisa una vez");
    }
}
