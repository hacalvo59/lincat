//! El trabajo de torno en la app: al elegir un torno del taller (Máquina → el torno), el
//! croquis activo es el medio perfil de la pieza: arriba del eje (una recta horizontal debajo
//! de todo), con el frente a la derecha. Se arma el trabajo de siempre (`cam_biblioteca::torno`), se escribe el programa
//! en el editor y se verifica con la simulación del torno: lo dice en el mensaje.

use crate::{App, Modal, Modo, TextoFijo};
use cam_biblioteca::contorno::Figura;
use cam_biblioteca::torno::{generar, muestras, perfil_de_figuras, verificar, PerfilTorno, ProcesoTorno, DESVIO_ADMITIDO, MAX_FIGURAS};
use core::fmt::Write;
use motor::q64::{Punto2, Q64};

/// Las muestras de la barra al verificar: una cada 0,05 mm, con el radio de afuera y el del
/// agujero, más la forma de la herramienta puesta (hasta 2 m de pieza: 2 × 40 220 + 4 806).
pub const MUESTRAS: usize = 90_000;
/// Los anillos de la pieza para verla girada (cada uno, un tramo donde los radios van en recta:
/// sobran para cualquier pieza dibujada).
pub const ANILLOS: usize = 4096;

impl App<'_> {
    /// Arma, escribe y verifica el trabajo de torno del croquis activo en la máquina
    /// `maquina`. Devuelve si quedó el programa en el editor.
    pub fn trabajo_de_torno(&mut self, maquina: &str) -> bool {
        // Las figuras del DXF importado; si no hay, las de los croquis de la cara que se
        // mecaniza (sin construcción ni puntos); si tampoco, las del croquis que se dibuja.
        let mut figs = [Figura::Linea { a: Punto2::ORIGEN, b: Punto2::ORIGEN }; MAX_FIGURAS + 1];
        let mut n = 0;
        fn poner(t: croquis::Trazo, figs: &mut [Figura], n: &mut usize) {
            let f = match t {
                croquis::Trazo::Linea { a, b } => Figura::Linea { a, b },
                croquis::Trazo::Arco { c, r, ang, barrido } => Figura::Arco { c, r, ang, barrido },
                croquis::Trazo::Punto(_) => return,
            };
            if *n < figs.len() {
                figs[*n] = f;
                *n += 1;
            }
        }
        if self.dxf_cargado && !self.dxf_del_diseno {
            for e in &self.dxf_elementos[..self.dxf_n_elementos] {
                if n < figs.len() {
                    figs[n] = e.figura;
                    n += 1;
                }
            }
        }
        if n == 0 {
            self.diseno.con_croquis_de_cara(|cs| {
                for c in cs {
                    c.trazos(|t, _| poner(t, &mut figs, &mut n));
                }
            });
        }
        if n == 0 {
            self.diseno.trazos(|t, _| poner(t, &mut figs, &mut n));
        }
        let perfil = match perfil_de_figuras(figs[..n].iter().copied()) {
            Ok(p) => p,
            Err(e) => {
                let mut t: TextoFijo<400> = TextoFijo::vacio();
                let _ = write!(t, "El croquis no es un perfil de torno: {e}. Dibujá el medio perfil de la pieza arriba del eje (una recta horizontal debajo de todo), con el frente a la derecha.");
                self.mensaje(maquina, t.como_str(), true);
                return false;
            }
        };
        let proceso = match ProcesoTorno::para(&perfil, &self.biblioteca) {
            Ok(p) => p,
            Err(e) => {
                let mut t: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(t, "No se puede armar el trabajo de torno: {e}.");
                self.mensaje(maquina, t.como_str(), true);
                return false;
            }
        };
        self.programa_de_torno(proceso, perfil)
    }

    /// Escribe el programa del trabajo `proceso` para la pieza `perfil` en el editor y lo
    /// verifica. Devuelve si quedó bien.
    pub(crate) fn programa_de_torno(&mut self, proceso: ProcesoTorno, perfil: PerfilTorno) -> bool {
        let decimales = self.config.corte.decimales;
        let biblioteca = &self.biblioteca;
        let mut resumen = None;
        let mut error = None;
        let carga = self.editor.cargar_desde(|buf| {
            let mut pos = 0usize;
            let mut desborde = false;
            match generar(&proceso, &perfil, biblioteca, decimales, |l| {
                if pos + l.len() <= buf.len() {
                    buf[pos..pos + l.len()].copy_from_slice(l);
                    pos += l.len();
                } else {
                    desborde = true;
                }
            }) {
                Ok(r) if !desborde => {
                    resumen = Some(r);
                    Ok(pos)
                }
                Ok(_) => Err(()),
                Err(e) => {
                    error = Some(e);
                    Err(())
                }
            }
        });
        let rs = match (carga, resumen, error) {
            (Ok(()), Some(rs), _) => rs,
            (_, _, Some(e)) => {
                let mut t: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(t, "{e}. Se cambia en Proceso (el trabajo de torno).");
                self.mensaje("No se pudo generar el programa de torno", t.como_str(), true);
                // El trabajo queda (para corregirlo en Proceso), aunque no haya programa.
                self.torno_trabajo = Some((proceso, perfil));
                return false;
            }
            _ => {
                self.mensaje("G-code demasiado grande", "El programa de torno no entra en el editor.", true);
                return false;
            }
        };
        // El programa a la vista, sin el bloque de la fresadora (la barra no es un bloque).
        self.tiene_archivo = false;
        self.titulo_sin_archivo = TextoFijo::de("torno → G-code (sin guardar)");
        self.vista.material = None;
        self.fijar_sujecion(&[]);
        self.bloque_del_proceso = false;
        self.fijar_ejes_programa(None);
        self.relieve_armado = None;
        self.verificacion = None;
        self.sim.fijar_bloque(None, false);
        // Como en el plano: el eje acostado y el radio hacia arriba.
        self.vista.camara.torno();
        self.programa_cambiado(true);
        self.modo = Modo::Programa;
        self.editor.marcar_modificado();
        self.version_generada = self.editor.version();
        self.torno_trabajo = Some((proceso, perfil));
        let mut t: TextoFijo<480> = TextoFijo::vacio();
        let _ = write!(
            t,
            "Barra de Ø{} mm. {} operaciones, {} pasadas, {} cambios de herramienta; {} líneas.",
            Mm(proceso.bruto.diametro),
            rs.operaciones,
            rs.pasadas,
            rs.cambios_herramienta,
            rs.lineas
        );
        let (bien, v) = self.verificar_torno();
        // Encuadrada con la pieza girada entera (los dos lados del eje), no solo el recorrido.
        let (_, area_vista) = self.areas();
        self.vista.encuadrar(area_vista);
        t.agregar(" ");
        t.agregar(v.como_str());
        self.mensaje(if bien { "Programa de torno" } else { "Programa de torno, con avisos" }, t.como_str(), !bien);
        bien
    }
}

impl App<'_> {
    /// El trabajo de torno a la vista, para cambiar sus operaciones (Proceso).
    pub(crate) fn abrir_trabajo_torno(&mut self) {
        let Some((proceso, perfil)) = self.torno_trabajo else {
            self.mensaje("Trabajo de torno", "No hay un trabajo de torno armado: elegí el torno en Máquina.", false);
            return;
        };
        self.ventana_torno.abrir(&proceso, &perfil);
        self.modal = Modal::Torno;
    }
}

/// ¿Es un programa de torno escrito por el CAM?
pub fn es_de_torno(texto: &[u8]) -> bool {
    texto.windows(TITULO.len()).take(256).any(|w| w == TITULO)
}

const TITULO: &[u8] = b"(generado por RustGraph CAM - TORNO)";

impl App<'_> {
    /// Verifica el programa del editor con el último trabajo de torno: la barra simulada.
    /// Devuelve si está bien y lo que dice.
    pub(crate) fn verificar_torno(&mut self) -> (bool, TextoFijo<320>) {
        let mut t: TextoFijo<320> = TextoFijo::vacio();
        let Some((proceso, perfil)) = self.torno_trabajo else {
            t.agregar("No hay un trabajo de torno armado: elegí el torno en Máquina.");
            return (false, t);
        };
        let pedidas = muestras(&proceso, &perfil);
        if pedidas > self.torno_muestras.len() {
            t.agregar("La pieza es muy larga para verificarla (hasta 2 m).");
            return (false, t);
        }
        let buf = &mut self.torno_muestras[..pedidas];
        let esquinas = |t: &mut TextoFijo<320>, v: &cam_biblioteca::torno::VerificacionTorno| {
            if v.en_esquinas > DESVIO_ADMITIDO {
                let _ = write!(t, " Las esquinas de adentro quedan con el radio de la punta (hasta {} mm).", Mm(v.en_esquinas));
            }
        };
        let resultado = verificar(self.editor.texto(), &proceso, &perfil, &self.biblioteca, buf, self.vista.anillos_mut());
        // La pieza que salió, girada en la vista (con este programa).
        let n = resultado.as_ref().map_or(0, |v| v.anillos);
        self.vista.fijar_anillos(n, self.editor.version());
        match resultado {
            Ok(v) if v.bien() => {
                let _ = write!(t, "Verificado con la forma de cada herramienta: sin choques y la pieza es el perfil{} (a menos de {} mm).", if perfil.agujero.is_some() { ", afuera y adentro" } else { "" }, Mm(DESVIO_ADMITIDO));
                esquinas(&mut t, &v);
                (true, t)
            }
            Ok(v) => {
                if v.choques > 0 {
                    let linea = v.primer_choque.unwrap_or(0);
                    let _ = if v.choques == 1 {
                        write!(t, "OJO: un movimiento toca material sin cortar (en la línea {linea}). ")
                    } else {
                        write!(t, "OJO: {} movimientos tocan material sin cortar (el primero en la línea {linea}). ", v.choques)
                    };
                }
                if v.desvio > DESVIO_ADMITIDO {
                    let _ = write!(t, "OJO: {} se aparta {} mm del perfil en Z{}.", if v.en_el_agujero { "el agujero" } else { "la pieza" }, Mm(v.desvio), Mm(v.donde));
                }
                esquinas(&mut t, &v);
                (false, t)
            }
            Err(e) => {
                let _ = write!(t, "No se pudo verificar: {e}.");
                (false, t)
            }
        }
    }
}

/// Un número en mm, con hasta tres decimales.
struct Mm(Q64);

impl core::fmt::Display for Mm {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut b = [0u8; 48];
        f.write_str(self.0.escribir_corto(3, &mut b))
    }
}
