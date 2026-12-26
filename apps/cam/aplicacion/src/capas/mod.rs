//! **Las capas del proceso y «Generar desde los cubos»** (paso 4; 2026-12-06): lo de la app del
//! proceso con el modelo de LINCAT. La lista de capas (cada capa del dibujo con su operación, su
//! profundidad y, si el taller la asigna, su herramienta) se edita en su ventana (`dialogo`) y se
//! guarda junto al dibujo (`pieza.capas`). Mientras no se editó, sale del proceso de siempre de la
//! app (las operaciones que tienen lugar en los cubos). Generar escribe el código G en el editor y
//! el código W junto al dibujo (`pieza.cw`). El trabajo lo hace la biblioteca
//! (`cam_biblioteca::capas`); acá quedan los avisos, el editor y los archivos.

pub mod dialogo;

use crate::config::TextoFijo;
use crate::{cinta, nombre_de, App, Modal, Modo, Pendiente};
use core::fmt::Write;
use cam_biblioteca::capas::{escribir_desde_croquis, escribir_w, figuras_a_croquis, lista_desde_proceso, EnBytes, Generado, ListaCapas, Programa, Traducido};
use cam_biblioteca::proceso::capas_del_dibujo;
use kernel::{self as k, Ruta};
use motor::q64::{Caja3, Punto3, Q64};

/// Cuenta lo que se escribiría, sin escribir (el ensayo antes de tocar el editor).
struct Contar(usize);

impl Write for Contar {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.0 += s.len();
        Ok(())
    }
}

impl App<'_> {
    /// La orden: si el editor tiene cambios, pregunta antes.
    pub(crate) fn pedir_generar_por_capas(&mut self) {
        self.con_cambios(Pendiente::GenerarCubos);
    }

    /// `pieza.dxf` → `pieza.<ext>` (junto al dibujo); vacía si el dibujo no tiene nombre.
    pub(crate) fn junto_al_dibujo(&self, ext: &[u8]) -> Option<Ruta> {
        let b = self.dxf_ruta.como_bytes();
        if b.is_empty() {
            return None;
        }
        let base = if b.len() > 4 && b[b.len() - 4..].eq_ignore_ascii_case(b".dxf") { &b[..b.len() - 4] } else { b };
        let mut r = Ruta::de(base).ok()?;
        r.agregar(ext).ok()?;
        Some(r)
    }

    /// Al cargar un dibujo: la lista de capas guardada junto a él (`pieza.capas`), si la hay.
    pub(crate) fn cargar_lista_capas(&mut self) {
        self.lista_editada = false;
        let Some(r) = self.junto_al_dibujo(b".capas") else { return };
        let mut buf = [0u8; 8 * 1024];
        let Ok(n) = k::leer_archivo(r.con_cero(), &mut buf) else { return };
        if let Some(l) = core::str::from_utf8(&buf[..n]).ok().and_then(|t| ListaCapas::leer(t).ok()) {
            self.lista_capas = l;
            self.lista_editada = true;
        }
    }

    /// Guarda la lista de capas junto al dibujo.
    fn guardar_lista_capas(&mut self) -> bool {
        let Some(r) = self.junto_al_dibujo(b".capas") else { return false };
        let mut buf = [0u8; 8 * 1024];
        let mut w = EnBytes::nuevo(&mut buf);
        if self.lista_capas.escribir(&mut w).is_err() {
            return false;
        }
        let n = w.n;
        k::guardar_seguro(r.con_cero(), &buf[..n], 0o644).is_ok()
    }

    /// La lista vigente: la editada, o la que sale del proceso de siempre (y lo que no pasó).
    fn lista_vigente(&mut self) -> Traducido {
        if self.lista_editada {
            return Traducido { capas: self.lista_capas.filas().len(), ..Traducido::default() };
        }
        match lista_desde_proceso(&self.proceso, true) {
            Ok((l, t)) => {
                self.lista_capas = l;
                t
            }
            Err(_) => Traducido::default(),
        }
    }

    /// La lista vigente para mostrar: si está vacía, una propuesta desde las capas del dibujo.
    pub(crate) fn capas_vigentes(&mut self) {
        self.lista_vigente();
        if self.lista_capas.esta_vacia() {
            let capas = capas_del_dibujo(&self.dxf_elementos[..self.dxf_n_elementos], &self.dxf_puntos[..self.dxf_n_puntos]);
            let m = self.proceso.material;
            self.lista_capas = ListaCapas::nueva([m.largo, m.ancho, m.espesor]);
            let _ = self.lista_capas.proponer(capas.iter().map(|c| (c.nombre, c.figuras as usize, c.puntos as usize)));
        }
    }

    /// **Abrir la ventana de capas**: con la lista vigente; si está vacía, una propuesta desde las
    /// capas del dibujo.
    pub(crate) fn abrir_capas(&mut self) {
        if !self.dxf_cargado {
            self.mensaje("Capas del proceso", "Primero importá un dibujo DXF (Proceso → Importar DXF).", false);
            return;
        }
        let capas = capas_del_dibujo(&self.dxf_elementos[..self.dxf_n_elementos], &self.dxf_puntos[..self.dxf_n_puntos]);
        self.capas_vigentes();
        let nombre: TextoFijo<80> = if self.dxf_ruta.como_bytes().is_empty() { TextoFijo::de("diseño sin guardar") } else { TextoFijo::de(nombre_de(self.dxf_ruta.como_bytes())) };
        let (lista, biblioteca) = (self.lista_capas, &self.biblioteca);
        self.ventana_capas.abrir(&lista, &capas, &biblioteca, nombre.como_str());
        self.modal = Modal::Capas;
        self.sucio = true;
    }

    /// La ventana devolvió la lista para generar: queda como la editada, se guarda y se genera.
    pub(crate) fn capas_aceptadas(&mut self) {
        self.modal = Modal::Ninguno;
        self.lista_capas = self.ventana_capas.lista;
        self.lista_editada = true;
        self.guardar_lista_capas();
        self.pedir_generar_por_capas();
    }

    /// **Generar desde los cubos**: el código G en el editor y el código W junto al dibujo.
    pub fn generar_por_capas(&mut self) -> bool {
        if !self.dxf_cargado {
            self.mensaje("Generar desde los cubos", "Primero importá un dibujo DXF (Proceso → Importar DXF).", false);
            return false;
        }
        let t = self.lista_vigente();
        if self.lista_capas.esta_vacia() {
            self.mensaje("Generar desde los cubos", "Ninguna operación del proceso tiene todavía su lugar en los cubos (perforado, grabado, vaciado o contorno, con su capa): armalas en Proceso → Capas del proceso.", false);
            return false;
        }
        // Las herramientas de las capas son las del setup del taller (la biblioteca de la app): el
        // CAM trabaja con la que se le asigna; el operador la deja o la cambia.
        let biblioteca = &self.biblioteca;
        let (p, sin_ficha) = match self.lista_capas.a_proceso(&biblioteca) {
            Ok(x) => x,
            Err(e) => {
                let mut m: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(m, "{e}.");
                self.mensaje("No se pudo generar desde los cubos", m.como_str(), true);
                return false;
            }
        };
        // El croquis, con las figuras del dibujo importado.
        let Some(esp) = self.cubos.as_mut() else {
            self.mensaje("Generar desde los cubos", "No hay memoria para el croquis.", true);
            return false;
        };
        let (elementos, puntos) = (&self.dxf_elementos[..self.dxf_n_elementos], &self.dxf_puntos[..self.dxf_n_puntos]);
        let (programa, leido) = match figuras_a_croquis(elementos, puntos, &p, esp.octavo, esp.croquis) {
            Ok(x) => x,
            Err(e) => {
                let mut m: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(m, "{e}.");
                self.mensaje("No se pudo generar desde los cubos", m.como_str(), true);
                return false;
            }
        };
        let Some(r) = self.volcar_g(&programa) else { return false };
        // El código W, junto al dibujo (en el búfer del DXF, que ya está leído).
        let guardado_w = self.guardar_codigo_w(&r.programa);
        // El aviso: lo hecho, y lo que quedó afuera.
        let mut a: TextoFijo<480> = TextoFijo::vacio();
        let _ = write!(a, "{} capas, {} líneas, {} agujeros, {} cambios de herramienta.", t.capas, r.resumen.lineas, r.resumen.agujeros, r.resumen.cambios);
        if r.vaciados > 0 {
            let _ = write!(a, " {} vaciados con sus pasadas.", r.vaciados);
        }
        if r.vaciados_con_borde > 0 {
            let _ = write!(a, " {} vaciados con solo el borde (el programa dice por qué).", r.vaciados_con_borde);
        }
        if t.sin_traducir > 0 {
            let _ = write!(a, " {} operaciones todavía van por «Generar G-code».", t.sin_traducir);
        }
        if t.sin_capa > 0 {
            let _ = write!(a, " {} sin capa (necesitan una).", t.sin_capa);
        }
        if leido.sin_capa > 0 {
            let _ = write!(a, " {} figuras en capas sin operación.", leido.sin_capa);
        }
        if sin_ficha > 0 {
            let _ = write!(a, " {sin_ficha} herramientas sin ficha.");
        }
        a.agregar(if guardado_w { " Código W junto al dibujo." } else { " El código W no se pudo guardar." });
        self.mensaje("Generado desde los cubos", a.como_str(), false);
        true
    }

    /// **El código G del croquis del espacio, en el editor** (con las pasadas de los vaciados con
    /// herramienta). Primero ensaya sin tocar el editor: si hay un error o no entra, avisa, deja el
    /// editor como estaba y devuelve `None`. Si sale, deja el programa a la vista para simular.
    pub(crate) fn volcar_g(&mut self, programa: &Programa) -> Option<Generado> {
        let biblioteca = &self.biblioteca;
        let esp = self.cubos.as_mut()?;
        let mut cuenta = Contar(0);
        let r = match escribir_desde_croquis(esp, programa, &biblioteca, &mut cuenta) {
            Err(e) => {
                let mut m: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(m, "{e}.");
                self.mensaje("No se pudo generar desde los cubos", m.como_str(), true);
                return None;
            }
            Ok(r) => r,
        };
        if cuenta.0 > self.editor.capacidad() {
            self.mensaje("G-code demasiado grande", "El programa no entra en el editor.", true);
            return None;
        }
        let mut lleno = false;
        let carga = self.editor.cargar_desde(|buf| {
            let mut g = EnBytes::nuevo(buf);
            let hecho = escribir_desde_croquis(esp, programa, &biblioteca, &mut g);
            lleno = g.lleno;
            hecho.map(|_| g.n)
        });
        if carga.is_err() || lleno {
            self.mensaje("No se pudo generar desde los cubos", "El programa cambió entre el ensayo y la escritura.", true);
            return None;
        }
        // La app: el programa nuevo, sin archivo, a la vista para simular y verificar.
        self.tiene_archivo = false;
        let mut titulo: TextoFijo<120> = if self.dxf_ruta.como_bytes().is_empty() { TextoFijo::de("diseño") } else { TextoFijo::de(nombre_de(self.dxf_ruta.como_bytes())) };
        titulo.agregar(" → G-code desde los cubos (sin guardar)");
        self.titulo_sin_archivo = titulo;
        // El bloque, con el cero en la esquina de la cara (el origen de cada cara lo pone el operador).
        let l = programa.lados;
        self.vista.material = Some(Caja3::new(Punto3::new(Q64::CERO, Q64::CERO, -l[2]), Punto3::new(l[0], l[1], Q64::CERO)));
        self.fijar_sujecion(&[]);
        self.bloque_del_proceso = true;
        self.sim.fijar_bloque(self.vista.material, false);
        self.programa_cambiado(true);
        self.modo = Modo::Programa;
        self.cinta.pestana = cinta::PESTANA_SIMULACION;
        self.editor.marcar_modificado();
        self.version_generada = self.editor.version();
        Some(r)
    }

    /// `pieza.dxf` → `pieza.cw`; `false` si no hay dibujo con nombre o no se pudo escribir.
    fn guardar_codigo_w(&mut self, prog: &Programa) -> bool {
        let Some(ruta) = self.junto_al_dibujo(b".cw") else { return false };
        let Some(esp) = self.cubos.as_ref() else { return false };
        let mut w = EnBytes::nuevo(self.dxf_texto);
        if escribir_w(esp.croquis, prog, &mut w).is_err() {
            return false;
        }
        let n = w.n;
        k::guardar_seguro(ruta.con_cero(), &self.dxf_texto[..n], 0o644).is_ok()
    }
}
