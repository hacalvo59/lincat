//! **Plegar bloques:** una línea que abre `{`, `(` o `[` y cierra varias líneas más abajo se
//! puede plegar: las líneas de adentro dejan de verse (la del cierre queda). En el margen, un
//! triángulo: ▾ se puede plegar, ▸ está plegado; un clic lo cambia. Ctrl+Mayús+[ pliega y
//! Ctrl+Mayús+] despliega la del cursor.
//!
//! Hasta [`MAX_PLIEGUES`] a la vez. Siguen a sus líneas al editar; si una edición toca lo que
//! está plegado, ese pliegue se abre (nunca se edita algo que no se ve). Si el cursor llega a
//! una línea oculta, su pliegue se abre.

use super::{cuenta_saltos, Editor};

/// Cuántos bloques puede haber plegados a la vez.
pub const MAX_PLIEGUES: usize = 64;

/// Los bloques plegados: (línea que abre, última línea oculta), desde 0.
pub(crate) struct Pliegues {
    p: [(u32, u32); MAX_PLIEGUES],
    n: usize,
}

impl Pliegues {
    pub(crate) const fn nuevos() -> Self {
        Self { p: [(0, 0); MAX_PLIEGUES], n: 0 }
    }

    pub(crate) const fn hay(&self) -> bool {
        self.n > 0
    }

    /// ¿Está oculta la línea `l`?
    pub(crate) fn oculta(&self, l: u32) -> bool {
        self.p[..self.n].iter().any(|&(d, h)| l > d && l <= h)
    }

    /// El pliegue que abre en la línea `l`.
    pub(crate) fn de(&self, l: u32) -> Option<usize> {
        self.p[..self.n].iter().position(|&(d, _)| d == l)
    }

    fn quitar(&mut self, i: usize) {
        self.p.copy_within(i + 1..self.n, i);
        self.n -= 1;
    }

    fn quedarse(&mut self, f: impl Fn(&(u32, u32)) -> bool) {
        let mut k = 0;
        for i in 0..self.n {
            if f(&self.p[i]) {
                self.p[k] = self.p[i];
                k += 1;
            }
        }
        self.n = k;
    }

    /// Algo cambió en las líneas [a, b]: se abren los pliegues que las tocan por dentro.
    pub(crate) fn tocar(&mut self, a: u32, b: u32) {
        self.quedarse(|&(d, h)| b <= d || a > h);
    }

    /// Se insertaron `saltos` saltos en la línea `l`.
    pub(crate) fn insertadas(&mut self, l: u32, saltos: u32) {
        // Escribir dentro de lo plegado lo abre (aunque no haya saltos).
        self.tocar(l, l);
        if saltos == 0 {
            return;
        }
        for (d, h) in &mut self.p[..self.n] {
            if *d >= l {
                *d += saltos;
                *h += saltos;
            }
        }
    }

    /// Se borraron `saltos` saltos desde la línea `l` (se juntaron `l..=l + saltos`).
    pub(crate) fn borradas(&mut self, l: u32, saltos: u32) {
        self.tocar(l, l + saltos);
        if saltos == 0 {
            return;
        }
        for (d, h) in &mut self.p[..self.n] {
            if *d > l {
                *d -= saltos;
                *h -= saltos;
            }
        }
    }
}

impl Editor<'_> {
    /// Si la línea `l` (desde 0) se puede plegar: la última línea que quedaría oculta.
    pub(crate) fn region_plegable(&self, l: u32) -> Option<u32> {
        let ini = self.offset_de_linea(l);
        let fin = self.fin_linea(ini);
        // El último paréntesis de la línea que cierra más abajo.
        let mut mejor = None;
        for i in ini..fin {
            if matches!(self.buf[i], b'{' | b'(' | b'[') {
                if let Some(j) = self.par_de(i) {
                    if j > fin {
                        mejor = Some(j);
                    }
                }
            }
        }
        let j = mejor?;
        let linea_cierre = l + cuenta_saltos(&self.buf[ini..j]);
        (linea_cierre >= l + 2).then_some(linea_cierre - 1)
    }

    /// Pliega el bloque que abre en la línea `linea` (desde 1). `false` si no hay bloque, si ya
    /// está plegado o si no hay lugar ([`MAX_PLIEGUES`]).
    pub fn plegar(&mut self, linea: u32) -> bool {
        let l = linea.saturating_sub(1);
        if linea == 0 || l >= self.total_lineas || self.pliegues.de(l).is_some() || self.pliegues.n == MAX_PLIEGUES {
            return false;
        }
        let Some(h) = self.region_plegable(l) else { return false };
        self.pliegues.p[self.pliegues.n] = (l, h);
        self.pliegues.n += 1;
        // El cursor no queda escondido: sube a la línea del bloque.
        if self.pliegues.oculta(self.cur_linea) {
            let ini = self.offset_de_linea(l);
            let fin = self.fin_linea(ini);
            self.ir_a(fin, false);
        }
        if self.pliegues.oculta(self.primera) {
            self.primera = l;
            self.primera_off = self.offset_de_linea(l);
        }
        true
    }

    /// Despliega el bloque de la línea `linea` (desde 1). `false` si no estaba plegado.
    pub fn desplegar(&mut self, linea: u32) -> bool {
        match self.pliegues.de(linea.saturating_sub(1)) {
            Some(i) if linea > 0 => {
                self.pliegues.quitar(i);
                true
            }
            _ => false,
        }
    }

    /// Pliega o despliega el bloque de la línea `linea` (desde 1).
    pub fn alternar_pliegue(&mut self, linea: u32) -> bool {
        self.desplegar(linea) || self.plegar(linea)
    }

    /// Pliega todos los bloques que se pueda (los de afuera primero). Devuelve cuántos.
    pub fn plegar_todo(&mut self) -> usize {
        let mut k = 0;
        let mut l = 0;
        while l < self.total_lineas {
            if !self.pliegues.oculta(l) && self.plegar(l + 1) {
                k += 1;
            }
            l += 1;
        }
        k
    }

    pub fn desplegar_todo(&mut self) {
        self.pliegues.n = 0;
    }

    /// ¿Está oculta la línea `linea` (desde 1)?
    pub fn linea_oculta(&self, linea: u32) -> bool {
        linea > 0 && self.pliegues.oculta(linea - 1)
    }

    /// ¿Está plegado el bloque de la línea `linea` (desde 1)?
    pub fn plegada(&self, linea: u32) -> bool {
        linea > 0 && self.pliegues.de(linea - 1).is_some()
    }

    /// Abre los pliegues que esconden la línea `l` (desde 0).
    pub(crate) fn mostrar_linea(&mut self, l: u32) {
        self.pliegues.quedarse(|&(d, h)| !(l > d && l <= h));
    }

    /// La línea visible que queda `filas` filas visibles después de `l` (o antes, si es negativo),
    /// sin pasarse de las puntas.
    pub(crate) fn mover_filas(&self, l: u32, filas: i64) -> u32 {
        if !self.pliegues.hay() {
            return (l as i64 + filas).clamp(0, self.total_lineas as i64 - 1) as u32;
        }
        let mut l = l;
        let mut resto = filas;
        while resto > 0 && l + 1 < self.total_lineas {
            l += 1;
            if !self.pliegues.oculta(l) {
                resto -= 1;
            }
        }
        while resto < 0 && l > 0 {
            l -= 1;
            if !self.pliegues.oculta(l) {
                resto += 1;
            }
        }
        // Si quedó en una oculta (al llegar a la punta), sube a la que se ve.
        while l > 0 && self.pliegues.oculta(l) {
            l -= 1;
        }
        l
    }

    /// Las filas visibles desde la línea `a` hasta la `b` (sin contar `b`); 0 si `b <= a`.
    pub(crate) fn filas_entre(&self, a: u32, b: u32) -> u32 {
        if b <= a {
            return 0;
        }
        if !self.pliegues.hay() {
            return b - a;
        }
        (a..b).filter(|&l| !self.pliegues.oculta(l)).count() as u32
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::{editor, tecla, txt};
    use bus::Evento;
    use motor::Point2D;
    use rustgraph_teclado::codigo;
    use std::vec;
    extern crate std;

    const CODIGO: &str = "fn a() {\n    uno();\n    dos();\n}\nfn b() {\n    tres();\n}\nfin";

    #[test]
    fn plegar_y_moverse() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, CODIGO);
        assert_eq!(e.region_plegable(0), Some(2));
        assert_eq!(e.region_plegable(1), None);
        assert_eq!(e.region_plegable(4), Some(5));
        assert!(e.plegar(1));
        assert!(!e.plegar(1));
        assert!(e.linea_oculta(2) && e.linea_oculta(3) && !e.linea_oculta(4));
        // Las flechas saltan lo plegado.
        e.ir_a(0, false);
        tecla(&mut e, codigo::ABAJO);
        assert_eq!(e.linea_cursor(), 4);
        tecla(&mut e, codigo::ARRIBA);
        assert_eq!(e.linea_cursor(), 1);
        assert_eq!(e.filas_entre(0, 7), 5);
        // Ir a una línea oculta abre su pliegue.
        e.ir_a_linea(3);
        assert!(!e.plegada(1));
        assert_eq!(e.linea_cursor(), 3);
    }

    #[test]
    fn el_cursor_no_queda_escondido_y_las_ediciones() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, CODIGO);
        e.ir_a_linea(2);
        assert!(e.plegar(1));
        // El cursor sube a la línea del bloque.
        assert_eq!(e.linea_cursor(), 1);
        // Escribir más abajo corre el pliegue con sus líneas.
        e.ir_a(0, false);
        assert!(e.insertar(b"// a\n"));
        assert!(e.plegada(2) && !e.plegada(1));
        assert!(e.linea_oculta(3) && e.linea_oculta(4));
        // Deshacer también.
        assert!(e.deshacer());
        assert!(e.plegada(1));
        // Reemplazar algo de adentro (que no se ve) abre el pliegue.
        e.reemplazar_todo(b"dos", b"DOS", crate::OpcionesBusqueda::default());
        assert!(txt(&e).contains("DOS"));
        assert!(!e.plegada(1));
    }

    #[test]
    fn plegar_todo_y_el_margen() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, CODIGO);
        assert_eq!(e.plegar_todo(), 2);
        assert_eq!(e.filas_entre(0, 8), 5);
        // La fila 1 (la segunda que se ve) es la línea 4 («}»): el clic va ahí.
        let area = e.area;
        let x = area.x + e.ancho_numeros() + super::super::MARGEN + 2;
        let y = area.y + super::super::MARGEN + super::super::ALTO_LINEA + 5;
        e.procesar(&Evento::MouseClick(Point2D::new(x, y)), area);
        assert_eq!(e.linea_cursor(), 4);
        // Un clic en el triángulo del margen (fila 0) despliega.
        let xm = area.x + e.ancho_numeros() - super::super::COL_PLIEGUE / 2;
        let y0 = area.y + super::super::MARGEN + 5;
        e.procesar(&Evento::MouseClick(Point2D::new(xm, y0)), area);
        assert!(!e.plegada(1));
        // Ctrl+Mayús+[ lo vuelve a plegar (con el cursor en la línea 1).
        e.ir_a(0, false);
        e.teclado.ctrl = true;
        e.teclado.mayus = true;
        tecla(&mut e, 26);
        e.teclado.ctrl = false;
        e.teclado.mayus = false;
        assert!(e.plegada(1));
        e.desplegar_todo();
        assert!(!e.plegada(1) && !e.plegada(5));
    }
}
