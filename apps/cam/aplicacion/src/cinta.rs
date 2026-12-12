//! Cinta de comandos: botones con
//! ícono y texto agrupados en pestañas (Croquis, Pieza, Proceso, Simulación),
//! más dos barras chicas: la de acceso rápido (en la barra de menú) y la
//! flotante de la vista (encuadrar y orientaciones).

use crate::diseno::{Accion, Herramienta};
use crate::iconos::{self as ic, Ico};
use crate::id;
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_render::{Capa, Estilo, Pintura, Rgb, Surface, NORMAL};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Alto de la franja de botones.
pub const ALTO_BOTONES: u32 = 70;
/// Alto de la fila de pestañas (debajo de los botones).
pub const ALTO_PESTANAS: u32 = 24;
/// Alto total de la cinta.
pub const ALTO_CINTA: u32 = ALTO_BOTONES + ALTO_PESTANAS;

const LADO_GRANDE: u32 = 28;
const LADO_CHICO: u32 = 16;
const ALTO_CHICO: i32 = 21;

/// Lo que hace un botón: una acción del diseño o un comando de la app.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Comando {
    Diseno(Accion),
    App(u16),
    /// Quitar esa restricción del sketch (desde su panel).
    QuitarRestriccion(u16),
}

/// Botón de la cinta.
pub struct Boton {
    pub cmd: Comando,
    pub texto: &'static str,
    /// Ayuda que aparece bajo el puntero (con el atajo).
    pub ayuda: &'static str,
    pub icono: Ico,
}

const fn b(cmd: Comando, texto: &'static str, ayuda: &'static str, icono: Ico) -> Boton {
    Boton { cmd, texto, ayuda, icono }
}
const fn h(x: Herramienta) -> Comando {
    Comando::Diseno(Accion::Herr(x))
}
const fn a(x: Accion) -> Comando {
    Comando::Diseno(x)
}
const fn c(x: u16) -> Comando {
    Comando::App(x)
}

/// Grupo: botones grandes (ícono arriba, texto abajo) o chicos (en columnas de tres).
pub struct Grupo {
    pub grande: bool,
    pub botones: &'static [Boton],
}

pub struct Pestana {
    pub titulo: &'static str,
    pub grupos: &'static [Grupo],
}

const MATERIAL: &[Grupo] = &[
    Grupo {
        grande: true,
        botones: &[
            b(c(id::NUEVO_DISENO), "Nuevo", "Trabajo nuevo: otro bloque de material", ic::NUEVO),
            b(c(id::MATERIAL), "Material", "Qué material es y sus medidas", ic::CUERPO),
            b(c(id::NUEVO_SKETCH), "Sketch", "Dibujar en una cara: elegí la cara antes o después", ic::CROQUIS_CARA),
        ],
    },
    Grupo {
        grande: true,
        botones: &[
            b(c(id::ABRIR_DISENO), "Abrir / DXF", "Abrir un trabajo, o un DXF como trabajo nuevo", ic::ABRIR),
            b(c(id::GUARDAR_DISENO), "Guardar", "Guardar el trabajo (.croquis)", ic::GUARDAR),
        ],
    },
    Grupo {
        grande: true,
        botones: &[
            b(c(id::VISTA_3D), "Bloque 3D", "Ver el bloque o volver al sketch", ic::PIEZA),
            b(c(id::PROPIEDADES_FISICAS), "Propiedades", "Masa y volumen de lo que queda", ic::MASA),
        ],
    },
];

// Las restricciones no van en la cinta: salen con lo elegido (botón derecho y,
// después, su panel).
const SKETCH: &[Grupo] = &[
    Grupo {
        grande: true,
        botones: &[b(c(id::TERMINAR_SKETCH), "Terminar", "Salir del sketch al bloque (Esc)", ic::ACEPTAR)],
    },
    Grupo {
        grande: true,
        botones: &[
            b(a(Accion::CortarExtrusion), "Cortar adentro", "Quitar lo de adentro del contorno: agujero, rebaje (N)", ic::CORTAR),
            b(a(Accion::Extruir), "Cortar alrededor", "Quitar lo de alrededor del contorno: recorte, relieve (B)", ic::ALREDEDOR),
        ],
    },
    Grupo {
        grande: true,
        botones: &[
            b(h(Herramienta::Seleccionar), "Elegir", "Elegir (S): figuras, áreas o ventana", ic::ELEGIR),
            b(h(Herramienta::Linea), "Línea", "Línea (L)", ic::LINEA),
            b(h(Herramienta::Rectangulo), "Rectángulo", "Rectángulo (R)", ic::RECTANGULO),
            b(h(Herramienta::Circulo), "Círculo", "Círculo (C)", ic::CIRCULO),
            b(h(Herramienta::Arco), "Arco", "Arco por centro (A)", ic::ARCO),
            b(h(Herramienta::Punto), "Punto", "Punto o agujero (P)", ic::PUNTO),
            b(h(Herramienta::Texto), "Texto", "Texto para grabar (Q)", ic::TEXTO),
        ],
    },
    Grupo {
        grande: false,
        botones: &[
            b(h(Herramienta::Recortar), "Recortar", "Recortar entidades (K)", ic::RECORTAR),
            b(a(Accion::Empalme), "Empalme", "Redondear las esquinas elegidas (G)", ic::EMPALME),
            b(a(Accion::Chaflan), "Chaflán", "Chaflán en las esquinas elegidas (J)", ic::CHAFLAN),
            b(a(Accion::Equidistancia), "Equidistancia", "Copia equidistante de lo elegido (U)", ic::EQUIDISTANCIA),
            b(a(Accion::Construccion), "Construcción", "Pasar lo elegido a geometría de construcción (X)", ic::CONSTRUCCION),
            b(a(Accion::Borrar), "Borrar", "Borrar lo elegido (Supr)", ic::BORRAR),
        ],
    },
    Grupo {
        grande: false,
        botones: &[
            b(h(Herramienta::Mover), "Mover", "Mover lo elegido (W)", ic::MOVER),
            b(h(Herramienta::Copiar), "Copiar", "Copiar lo elegido", ic::COPIAR),
            b(h(Herramienta::Rotar), "Rotar", "Rotar lo elegido (Y)", ic::ROTAR),
            b(h(Herramienta::Espejo), "Simetría", "Copia reflejada de lo elegido (I)", ic::ESPEJO),
            b(a(Accion::MatrizRectangular), "Matriz lineal", "Matriz rectangular de lo elegido", ic::MATRIZ_RECT),
            b(h(Herramienta::MatrizCircular), "Matriz circular", "Matriz circular de lo elegido", ic::MATRIZ_CIRC),
        ],
    },
    Grupo {
        grande: false,
        botones: &[
            b(a(Accion::Cota), "Cota", "Cota inteligente (D)", ic::COTA),
            b(a(Accion::CotaH), "Cota horiz.", "Cota horizontal", ic::COTA_H),
            b(a(Accion::CotaV), "Cota vert.", "Cota vertical", ic::COTA_V),
        ],
    },
];

const MAQUINADO: &[Grupo] = &[
    Grupo {
        grande: true,
        botones: &[
            b(a(Accion::CortarExtrusion), "Cortar adentro", "Quitar lo de adentro del contorno: agujero, rebaje (N)", ic::CORTAR),
            b(a(Accion::Extruir), "Cortar alrededor", "Quitar lo de alrededor del contorno: recorte, relieve (B)", ic::ALREDEDOR),
        ],
    },
    Grupo {
        grande: true,
        botones: &[
            b(c(id::REDONDEO), "Redondeo", "Redondear las aristas elegidas en el bloque", ic::EMPALME),
            b(c(id::CHAFLAN_3D), "Chaflán", "Chaflán en las aristas elegidas en el bloque", ic::CHAFLAN),
        ],
    },
    Grupo {
        grande: true,
        botones: &[b(c(id::NUEVO_SKETCH), "Sketch", "Dibujar en una cara: elegí la cara antes o después", ic::CROQUIS_CARA)],
    },
];

const MAQUINA: &[Grupo] = &[
    Grupo {
        grande: true,
        botones: &[
            b(c(id::MAQUINA_FRESADORA), "Fresadora", "Máquina: fresadora (crea el grupo de máquina)", ic::MAQUINA),
            b(c(id::MAQUINA_ROUTER), "Router", "Máquina: router", ic::MAQUINA),
        ],
    },
    Grupo {
        grande: true,
        botones: &[b(c(id::PLANEADO), "Planeado", "Operación nueva: planear la cara de arriba del material", ic::CUERPO)],
    },
    Grupo {
        grande: true,
        botones: &[
            b(c(id::GESTOR_TRAYECTORIAS), "Trayectorias", "Gestor de trayectorias (Alt+O)", ic::TRAYECTORIAS),
            b(c(id::REPRODUCIR), "Backplot", "Ver el recorrido", ic::BACKPLOT),
            b(c(id::VERIFICAR), "Verify", "Simular con material y verificar", ic::VERIFICAR),
            b(c(id::POST), "Post", "Generar el G-code y guardarlo", ic::POST),
        ],
    },
];

const PROCESO: &[Grupo] = &[
    Grupo {
        grande: true,
        botones: &[
            b(c(id::PROCESO), "Proceso", "Operaciones, material y setup (Ctrl+P)", ic::PROCESO),
            b(c(id::HERRAMIENTAS), "Herramientas", "Biblioteca de herramientas", ic::HERRAMIENTAS),
            b(c(id::GENERAR), "G-code", "Generar el G-code", ic::GENERAR),
        ],
    },
    Grupo {
        grande: true,
        botones: &[
            b(c(id::IMPORTAR_DXF), "Importar DXF", "Importar un dibujo DXF (Ctrl+I)", ic::IMPORTAR),
            b(c(id::EXPORTAR_USB), "A USB", "Exportar el programa a un USB", ic::USB),
            b(c(id::ENVIAR_RED), "A la CNC", "Enviar el programa a la CNC por red", ic::RED),
        ],
    },
];

const SIMULACION: &[Grupo] = &[Grupo {
    grande: true,
    botones: &[
        b(c(id::REPRODUCIR), "Simular", "Reproducir o pausar", ic::REPRODUCIR),
        b(c(id::PASO), "Paso", "Avanzar un movimiento", ic::PASO),
        b(c(id::DETENER), "Detener", "Detener y volver al inicio", ic::DETENER),
        b(c(id::AL_INICIO), "Al inicio", "Volver al inicio sin detener", ic::AL_INICIO),
        b(c(id::VER_MATERIAL), "Material", "Ver el material que se va cortando, o el recorrido en líneas", ic::VISTA_SOLIDO),
        b(c(id::VERIFICAR), "Verificar", "Correr el programa entero y marcar los choques en rojo", ic::ACEPTAR),
    ],
}];

pub const PESTANAS: &[Pestana] = &[
    Pestana { titulo: "Material", grupos: MATERIAL },
    Pestana { titulo: "Sketch", grupos: SKETCH },
    Pestana { titulo: "Maquinado", grupos: MAQUINADO },
    Pestana { titulo: "Máquina", grupos: MAQUINA },
    Pestana { titulo: "Simulación", grupos: SIMULACION },
    Pestana { titulo: "G-code", grupos: PROCESO },
];

pub const PESTANA_MATERIAL: usize = 0;
pub const PESTANA_SKETCH: usize = 1;
pub const PESTANA_MAQUINADO: usize = 2;
pub const PESTANA_MAQUINA: usize = 3;
/// Índice de la pestaña Simulación (la app la elige al pasar al programa).
pub const PESTANA_SIMULACION: usize = 4;

/// Posición de un botón: (grupo, índice).
type Pos = (usize, usize);

/// Rectángulo con sombra suave para ayudas y barras flotantes.
pub(crate) fn caja_flotante(s: &Surface, r: Rect, radio: u32, p: &Paleta) {
    let fondo = if p.oscura { mezclar(Rgb::new(255, 255, 255), p.fondo, 14) } else { p.vista };
    let e = Estilo::vacio()
        .con(Capa::Sombra { dx: 0, dy: 3, blur: 10, spread: 0, color: Rgb::new(0, 0, 0), alpha: if p.oscura { 150 } else { 60 } }, NORMAL)
        .con(Capa::Relleno(Pintura::Solido(fondo)), NORMAL)
        .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: rustgraph_render::Lado::Dentro }, NORMAL);
    s.pintar_estilo(r, radio, &e, NORMAL);
}

/// Ayuda bajo un rectángulo, sin salirse de la pantalla.
pub fn dibujar_ayuda_en(s: &Surface, p: &Paleta, debajo_de: Rect, texto: &str) {
    if texto.is_empty() {
        return;
    }
    let w = ancho_texto_con(texto, &Fuente::PEQUENA) + 16;
    let sb = s.bounds();
    let x = debajo_de.x.min(sb.right() as i32 - w as i32 - 4).max(4);
    let r = Rect::new(x, debajo_de.bottom() as i32 + 6, w, 24);
    caja_flotante(s, r, 6, p);
    dibujar_texto_con(s, r.x + 8, r.y + 4, texto, &Fuente::PEQUENA, p.texto);
}

pub struct Cinta {
    pub pestana: usize,
    /// Los botones; las pestañas van aparte, debajo de la franja de paneles.
    area: Rect,
    area_pestanas: Rect,
    hover: Option<Pos>,
    presionado: Option<Pos>,
    hover_pestana: Option<usize>,
}

impl Cinta {
    pub const fn nueva() -> Self {
        Self { pestana: PESTANA_MATERIAL, area: Rect { x: 0, y: 0, w: 0, h: 0 }, area_pestanas: Rect { x: 0, y: 0, w: 0, h: 0 }, hover: None, presionado: None, hover_pestana: None }
    }

    fn ancho_grande(t: &str) -> i32 {
        (ancho_texto_con(t, &Fuente::PEQUENA) as i32 + 12).max(50)
    }

    /// Rectángulo de cada botón de la pestaña activa: llama `f(pos, rect)`.
    fn recorrer(&self, mut f: impl FnMut(Pos, Rect) -> bool) {
        let mut x = self.area.x + 6;
        let y = self.area.y + 3;
        for (g, grupo) in PESTANAS[self.pestana].grupos.iter().enumerate() {
            if g > 0 {
                x += 7; // separador
            }
            if grupo.grande {
                for (i, bt) in grupo.botones.iter().enumerate() {
                    let w = Self::ancho_grande(bt.texto);
                    if f((g, i), Rect::new(x, y, w as u32, ALTO_BOTONES - 6)) {
                        return;
                    }
                    x += w + 2;
                }
            } else {
                for col in grupo.botones.chunks(3).enumerate() {
                    let (k, botones) = col;
                    let w = botones.iter().map(|bt| ancho_texto_con(bt.texto, &Fuente::PEQUENA) as i32).max().unwrap_or(0) + LADO_CHICO as i32 + 12;
                    for (j, _) in botones.iter().enumerate() {
                        let r = Rect::new(x, y + 1 + j as i32 * (ALTO_CHICO + 1), w as u32, ALTO_CHICO as u32);
                        if f((g, k * 3 + j), r) {
                            return;
                        }
                    }
                    x += w + 2;
                }
            }
        }
    }

    /// Separadores entre grupos (x de cada uno).
    fn separadores(&self, mut f: impl FnMut(i32)) {
        let mut ultimo_grupo = 0;
        let mut fin = 0;
        self.recorrer(|(g, _), r| {
            if g != ultimo_grupo {
                f(fin + 4);
                ultimo_grupo = g;
            }
            fin = fin.max(r.right() as i32);
            false
        });
    }

    fn boton(&self, (g, i): Pos) -> &'static Boton {
        &PESTANAS[self.pestana].grupos[g].botones[i]
    }

    fn boton_en(&self, p: Point2D) -> Option<Pos> {
        let mut hallado = None;
        self.recorrer(|pos, r| {
            if r.contains(p) {
                hallado = Some(pos);
                return true;
            }
            false
        });
        hallado
    }

    /// Dónde está el botón de `cmd` en la pestaña activa.
    pub fn rect_comando(&self, cmd: Comando) -> Option<Rect> {
        let mut hallado = None;
        self.recorrer(|pos, r| {
            if self.boton(pos).cmd == cmd {
                hallado = Some(r);
                return true;
            }
            false
        });
        hallado
    }

    pub fn rect_pestana(&self, i: usize) -> Rect {
        let mut x = self.area_pestanas.x + 6;
        let y = self.area_pestanas.y;
        for (k, t) in PESTANAS.iter().enumerate() {
            let w = ancho_texto_con(t.titulo, &Fuente::PEQUENA) as i32 + 28;
            if k == i {
                return Rect::new(x, y, w as u32, ALTO_PESTANAS - 1);
            }
            x += w + 2;
        }
        Rect::new(0, 0, 0, 0)
    }

    /// `(redibujar, comando)`. `area`: los botones; `pestanas`: su fila.
    pub fn procesar(&mut self, ev: &Evento, area: Rect, pestanas: Rect) -> (bool, Option<Comando>) {
        self.area = area;
        self.area_pestanas = pestanas;
        match *ev {
            Evento::MouseMove(p) => {
                let h = self.boton_en(p);
                let hp = (0..PESTANAS.len()).find(|&i| self.rect_pestana(i).contains(p));
                let cambio = h != self.hover || hp != self.hover_pestana;
                self.hover = h;
                self.hover_pestana = hp;
                (cambio, None)
            }
            Evento::MouseClick(p) => {
                if let Some(i) = (0..PESTANAS.len()).find(|&i| self.rect_pestana(i).contains(p)) {
                    self.pestana = i;
                    self.hover = None;
                    return (true, None);
                }
                self.presionado = self.boton_en(p);
                (self.presionado.is_some() || area.contains(p) || pestanas.contains(p), None)
            }
            Evento::MouseSuelto(p) => {
                let antes = self.presionado.take();
                let cmd = antes.filter(|&pos| self.boton_en(p) == Some(pos)).map(|pos| self.boton(pos).cmd);
                (antes.is_some(), cmd)
            }
            _ => (false, None),
        }
    }

    /// `activo(cmd)` dice si el botón se ve encendido (herramienta en uso, vista 3D…).
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, pestanas: Rect, activo: impl Fn(Comando) -> bool) {
        self.area = area;
        self.area_pestanas = pestanas;
        s.fill_rect(area, p.fondo);
        // Fila de pestañas (debajo de los paneles, bajo la cinta).
        let fila = pestanas;
        s.fill_rect(fila, p.cabecera);
        s.fill_rect(Rect::new(fila.x, fila.y, fila.w, 1), p.borde());
        s.fill_rect(Rect::new(fila.x, fila.bottom() as i32 - 1, fila.w, 1), p.borde());
        for (i, t) in PESTANAS.iter().enumerate() {
            let r = self.rect_pestana(i);
            let sel = i == self.pestana;
            if sel {
                s.fill_rect(Rect::new(r.x, r.y, r.w, r.h), p.fondo);
                s.fill_rect(Rect::new(r.x, r.bottom() as i32 - 2, r.w, 2), p.acento);
            } else if self.hover_pestana == Some(i) {
                s.fill_rect(r, p.control_hover());
            }
            let w = ancho_texto_con(t.titulo, &Fuente::PEQUENA) as i32;
            dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + 3, t.titulo, &Fuente::PEQUENA, if sel { p.texto } else { p.texto_tenue });
        }
        // Botones.
        let sv = s.con_recorte(Rect::new(area.x, area.y, area.w, ALTO_BOTONES));
        self.separadores(|x| sv.fill_rect(Rect::new(x, area.y + 8, 1, ALTO_BOTONES - 16), p.borde()));
        let grupos = PESTANAS[self.pestana].grupos;
        self.recorrer(|pos, r| {
            let bt = &grupos[pos.0].botones[pos.1];
            let encendido = activo(bt.cmd);
            let fondo = if self.presionado == Some(pos) {
                Some(p.control_presionado())
            } else if encendido {
                Some(mezclar(p.acento, p.fondo, 80))
            } else if self.hover == Some(pos) {
                Some(p.control_hover())
            } else {
                None
            };
            if let Some(f) = fondo {
                sv.fill_rounded_rect(r, 6, f);
            }
            if encendido {
                sv.stroke_rounded_rect(r, 6, 1, p.acento);
            }
            if grupos[pos.0].grande {
                bt.icono.dibujar(&sv, r.centro().x, r.y + 6 + LADO_GRANDE as i32 / 2, LADO_GRANDE, p.texto, p.acento);
                let w = ancho_texto_con(bt.texto, &Fuente::PEQUENA) as i32;
                dibujar_texto_con(&sv, r.x + (r.w as i32 - w) / 2, r.y + 40, bt.texto, &Fuente::PEQUENA, p.texto);
            } else {
                bt.icono.dibujar(&sv, r.x + 4 + LADO_CHICO as i32 / 2, r.centro().y, LADO_CHICO, p.texto, p.acento);
                dibujar_texto_con(&sv, r.x + LADO_CHICO as i32 + 10, r.y + 2, bt.texto, &Fuente::PEQUENA, p.texto);
            }
            false
        });
    }

    /// Ayuda del botón bajo el puntero (llamar al final, queda encima).
    pub fn dibujar_ayuda(&self, s: &Surface, p: &Paleta) {
        let Some(pos) = self.hover else { return };
        if self.presionado.is_some() {
            return;
        }
        let mut rect = None;
        self.recorrer(|q, r| {
            if q == pos {
                rect = Some(r);
                return true;
            }
            false
        });
        if let Some(r) = rect {
            dibujar_ayuda_en(s, p, r, self.boton(pos).ayuda);
        }
    }
}

// ── Barras chicas de íconos ──────────────────────────────────────────

/// Botón de una barra chica: ícono, comando de la app y ayuda. `id` 0 = separador.
pub struct BotonChico {
    pub icono: Ico,
    pub id: u16,
    pub ayuda: &'static str,
}

pub const fn bc(icono: Ico, id: u16, ayuda: &'static str) -> BotonChico {
    BotonChico { icono, id, ayuda }
}
pub const SEPARADOR: BotonChico = BotonChico { icono: ic::BORRAR, id: 0, ayuda: "" };

/// Barra de íconos chicos: la de acceso rápido o la flotante de la vista.
pub struct BarraChica {
    botones: &'static [BotonChico],
    /// Esquina de la barra (la fija quien la dibuja).
    origen: Point2D,
    lado: i32,
    flotante: bool,
    hover: Option<usize>,
    presionado: Option<usize>,
}

impl BarraChica {
    pub const fn nueva(botones: &'static [BotonChico], lado: i32, flotante: bool) -> Self {
        Self { botones, origen: Point2D { x: 0, y: 0 }, lado, flotante, hover: None, presionado: None }
    }

    /// Ancho total de la barra.
    pub fn ancho(&self) -> u32 {
        let pad = if self.flotante { 8 } else { 0 };
        (self.botones.iter().map(|b| if b.id == 0 { 9 } else { self.lado + 2 }).sum::<i32>() + pad) as u32
    }

    pub fn rect(&self) -> Rect {
        Rect::new(self.origen.x, self.origen.y, self.ancho(), self.lado as u32 + if self.flotante { 8 } else { 0 })
    }

    /// Ubica la barra con su esquina en `p`.
    pub fn ubicar(&mut self, p: Point2D) {
        self.origen = p;
    }

    fn rect_boton(&self, i: usize) -> Rect {
        let pad = if self.flotante { 4 } else { 0 };
        let mut x = self.origen.x + pad;
        for (k, b) in self.botones.iter().enumerate() {
            let w = if b.id == 0 { 9 } else { self.lado + 2 };
            if k == i {
                return Rect::new(x, self.origen.y + pad, if b.id == 0 { 1 } else { self.lado as u32 }, self.lado as u32);
            }
            x += w;
        }
        Rect::new(0, 0, 0, 0)
    }

    fn boton_en(&self, p: Point2D) -> Option<usize> {
        (0..self.botones.len()).find(|&i| self.botones[i].id != 0 && self.rect_boton(i).contains(p))
    }

    /// `(redibujar, id)`. Un clic sobre la barra (aunque no en un botón) la usa igual.
    pub fn procesar(&mut self, ev: &Evento) -> (bool, Option<u16>, bool) {
        match *ev {
            Evento::MouseMove(p) => {
                let h = self.boton_en(p);
                let cambio = h != self.hover;
                self.hover = h;
                (cambio, None, false)
            }
            Evento::MouseClick(p) => {
                self.presionado = self.boton_en(p);
                (self.presionado.is_some(), None, self.rect().contains(p))
            }
            Evento::MouseSuelto(p) => {
                let antes = self.presionado.take();
                let id = antes.filter(|&i| self.boton_en(p) == Some(i)).map(|i| self.botones[i].id);
                (antes.is_some(), id, antes.is_some())
            }
            _ => (false, None, false),
        }
    }

    pub fn dibujar(&self, s: &Surface, p: &Paleta, activo: impl Fn(u16) -> bool) {
        if self.flotante {
            caja_flotante(s, self.rect(), 8, p);
        }
        for (i, b) in self.botones.iter().enumerate() {
            let r = self.rect_boton(i);
            if b.id == 0 {
                s.fill_rect(Rect::new(r.x + 4, r.y + 4, 1, r.h.saturating_sub(8)), p.borde());
                continue;
            }
            let encendido = activo(b.id);
            let fondo = if self.presionado == Some(i) {
                Some(p.control_presionado())
            } else if encendido {
                Some(mezclar(p.acento, p.fondo, 90))
            } else if self.hover == Some(i) {
                Some(p.control_hover())
            } else {
                None
            };
            if let Some(f) = fondo {
                s.fill_rounded_rect(r, 6, f);
            }
            let lado = (self.lado as u32).saturating_sub(8).max(12);
            b.icono.dibujar(s, r.centro().x, r.centro().y, lado, p.texto, p.acento);
        }
    }

    pub fn dibujar_ayuda(&self, s: &Surface, p: &Paleta) {
        if let (Some(i), None) = (self.hover, self.presionado) {
            dibujar_ayuda_en(s, p, self.rect_boton(i), self.botones[i].ayuda);
        }
    }
}

/// Acceso rápido, en la barra de menú.
pub const RAPIDA: &[BotonChico] = &[
    bc(ic::NUEVO, id::NUEVO, "Nuevo (Ctrl+N)"),
    bc(ic::ABRIR, id::ABRIR, "Abrir (Ctrl+O)"),
    bc(ic::GUARDAR, id::GUARDAR, "Guardar (Ctrl+S)"),
    SEPARADOR,
    bc(ic::DESHACER, id::DESHACER, "Deshacer (Ctrl+Z)"),
    bc(ic::REHACER, id::REHACER, "Rehacer (Ctrl+Y)"),
];

/// Barra flotante de la vista del modelo.
pub const VISTA_MODELO: &[BotonChico] = &[
    bc(ic::ENCUADRAR, id::ENCUADRAR, "Encuadrar (ver todo)"),
    SEPARADOR,
    bc(ic::ISOMETRICA, id::ISOMETRICA, "Isométrica"),
    bc(ic::SUPERIOR, id::SUPERIOR, "Superior"),
    bc(ic::FRONTAL, id::FRONTAL, "Frontal"),
    bc(ic::LATERAL, id::LATERAL, "Lateral"),
    SEPARADOR,
    bc(ic::VISTA_SOLIDO, id::ESTILO_SOLIDO, "Sólido (sombreado con aristas)"),
    bc(ic::VISTA_TRANSPARENTE, id::ESTILO_TRANSPARENTE, "Transparente (se ve lo de atrás)"),
    bc(ic::VISTA_ALAMBRE, id::ESTILO_ALAMBRE, "Alambre (solo aristas)"),
    SEPARADOR,
    bc(ic::CROQUIS, id::VER_CROQUIS, "Volver al croquis"),
];

/// Barra flotante de la vista del programa.
pub const VISTA_PROGRAMA: &[BotonChico] = &[
    bc(ic::ENCUADRAR, id::ENCUADRAR, "Encuadrar (ver todo)"),
    SEPARADOR,
    bc(ic::ISOMETRICA, id::ISOMETRICA, "Isométrica"),
    bc(ic::SUPERIOR, id::SUPERIOR, "Superior"),
    bc(ic::FRONTAL, id::FRONTAL, "Frontal"),
    bc(ic::LATERAL, id::LATERAL, "Lateral"),
];
