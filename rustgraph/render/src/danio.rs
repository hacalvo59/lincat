//! Registro de daño: qué zonas de la pantalla cambiaron y hay que repintar.
//!
//! Regla del repintado parcial: lo que no está en el daño NO se toca. Cada zona
//! dañada se rellena con el fondo y se vuelve a dibujar la escena recortada a ella
//! (`Surface::con_recorte`), así lo viejo desaparece y solo se dibuja lo nuevo.
//!
//! Tamaño fijo (sin alloc): `MAX_DANIO` rects. Si se llena, todo se funde en una
//! sola caja que los contiene: nunca se pierde una zona, a lo sumo se repinta de más.

use motor::Rect;

/// Cantidad fija de zonas dañadas por frame.
pub const MAX_DANIO: usize = 16;

/// Zonas dañadas de UN frame.
#[derive(Copy, Clone, Debug)]
pub struct Danio {
    rects: [Rect; MAX_DANIO],
    n: usize,
}

impl Danio {
    pub const fn nuevo() -> Self {
        Self { rects: [Rect::new(0, 0, 0, 0); MAX_DANIO], n: 0 }
    }

    pub const fn esta_vacio(&self) -> bool {
        self.n == 0
    }

    pub fn limpiar(&mut self) {
        self.n = 0;
    }

    /// Zonas actuales (disjuntas o no: solaparse solo cuesta repintar de más).
    pub fn rects(&self) -> &[Rect] {
        &self.rects[..self.n]
    }

    /// Caja que contiene todo el daño (vacía si no hay daño).
    pub fn caja(&self) -> Rect {
        let mut c = Rect::new(0, 0, 0, 0);
        for r in self.rects() {
            c = c.union(r);
        }
        c
    }

    /// Marca `r` como dañado. Se funde con una zona que lo toque; si no hay
    /// lugar, todo pasa a ser una sola caja.
    pub fn marcar(&mut self, r: Rect) {
        if r.is_empty() {
            return;
        }
        // Fundir con la primera zona que se solape (o la contenga).
        let mut i = 0;
        while i < self.n {
            if self.rects[i].outset(1).intersect(&r).is_some() {
                let u = self.rects[i].union(&r);
                // Quitar i y volver a marcar la unión: puede tocar a otras zonas.
                self.n -= 1;
                self.rects[i] = self.rects[self.n];
                self.marcar(u);
                return;
            }
            i += 1;
        }
        if self.n == MAX_DANIO {
            let c = self.caja().union(&r);
            self.rects[0] = c;
            self.n = 1;
            return;
        }
        self.rects[self.n] = r;
        self.n += 1;
    }

    /// Recorta todo el daño a `lim` (la pantalla).
    pub fn recortar(&mut self, lim: Rect) {
        let mut i = 0;
        while i < self.n {
            match self.rects[i].intersect(&lim) {
                Some(r) => {
                    self.rects[i] = r;
                    i += 1;
                }
                None => {
                    self.n -= 1;
                    self.rects[i] = self.rects[self.n];
                }
            }
        }
    }
}

impl Default for Danio {
    fn default() -> Self {
        Self::nuevo()
    }
}

/// Daño con doble buffer (page flip). El buffer trasero tiene el frame de hace
/// DOS presents, así que hay que repintar el daño de este frame más el del
/// anterior. Al arrancar, los dos buffers son basura: ambos se pintan enteros.
#[derive(Copy, Clone, Debug)]
pub struct DanioDoble {
    actual: Danio,
    previo: Danio,
    pantalla: Rect,
}

impl DanioDoble {
    pub fn nuevo(pantalla: Rect) -> Self {
        let mut d = Self { actual: Danio::nuevo(), previo: Danio::nuevo(), pantalla };
        d.actual.marcar(pantalla);
        d.previo.marcar(pantalla);
        d
    }

    /// Marca una zona que cambió en este frame.
    pub fn marcar(&mut self, r: Rect) {
        self.actual.marcar(r);
    }

    /// Toda la pantalla (cambio de tema, pérdida de flags, etc.).
    pub fn marcar_todo(&mut self) {
        self.actual.marcar(self.pantalla);
    }

    /// ¿Hubo algún cambio en este frame? (Si no, no hace falta ni present.)
    pub const fn hay_cambios(&self) -> bool {
        !self.actual.esta_vacio()
    }

    /// Lo que hay que repintar en el buffer trasero: actual ∪ previo.
    pub fn a_pintar(&self) -> Danio {
        let mut d = self.actual;
        for r in self.previo.rects() {
            d.marcar(*r);
        }
        d.recortar(self.pantalla);
        d
    }

    /// Llamar después de cada present: el daño actual pasa a ser el previo.
    pub fn tras_present(&mut self) {
        self.previo = self.actual;
        self.actual.limpiar();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn funde_solapados_y_separa_lejanos() {
        let mut d = Danio::nuevo();
        d.marcar(Rect::new(0, 0, 10, 10));
        d.marcar(Rect::new(5, 5, 10, 10));
        assert_eq!(d.rects(), &[Rect::new(0, 0, 15, 15)]);
        d.marcar(Rect::new(100, 100, 4, 4));
        assert_eq!(d.rects().len(), 2);
        d.marcar(Rect::new(0, 0, 0, 0));
        assert_eq!(d.rects().len(), 2);
    }

    #[test]
    fn lleno_se_funde_en_una_caja() {
        let mut d = Danio::nuevo();
        for i in 0..(MAX_DANIO as i32 + 1) {
            d.marcar(Rect::new(i * 20, 0, 5, 5));
        }
        assert_eq!(d.rects().len(), 1);
        assert_eq!(d.rects()[0], Rect::new(0, 0, MAX_DANIO as u32 * 20 + 5, 5));
    }

    #[test]
    fn doble_buffer_repinta_dos_frames() {
        let pant = Rect::new(0, 0, 100, 100);
        let mut d = DanioDoble::nuevo(pant);
        assert_eq!(d.a_pintar().rects(), &[pant]);
        d.tras_present();
        // Segundo frame: el otro buffer también es basura.
        assert_eq!(d.a_pintar().rects(), &[pant]);
        d.tras_present();
        assert!(!d.hay_cambios());
        assert!(d.a_pintar().esta_vacio());

        let a = Rect::new(10, 10, 5, 5);
        d.marcar(a);
        d.tras_present();
        // Frame siguiente sin cambios nuevos: el buffer trasero aún no tiene `a`.
        assert_eq!(d.a_pintar().rects(), &[a]);
        d.tras_present();
        assert!(d.a_pintar().esta_vacio());
    }

    #[test]
    fn recorta_a_pantalla() {
        let mut d = DanioDoble::nuevo(Rect::new(0, 0, 50, 50));
        d.tras_present();
        d.tras_present();
        d.marcar(Rect::new(40, 40, 30, 30));
        assert_eq!(d.a_pintar().rects(), &[Rect::new(40, 40, 10, 10)]);
    }
}
