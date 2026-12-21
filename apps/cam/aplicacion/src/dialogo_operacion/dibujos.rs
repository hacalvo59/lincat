//! Lo que el diálogo dibuja encima de sus hojas: es dibujo de la operación, no son controles. El
//! esquema en vivo de la entrada y la salida, los agujeros sobre la pieza (con su orden: se
//! eligen con un clic), el dibujo de las alturas de enlace y la vista previa del recorrido; y las
//! marcas del árbol de páginas.

use super::{a_pantalla, q, Dibujo, Pagina, VentanaOperacion, PAGINAS};
use crate::config::TextoFijo;
use crate::gestor::huella_punto;
use cam_biblioteca::proceso::Profundidad;
use core::fmt::Write;
use motor::q64::{Punto2, Q64};
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{dibujar_texto_con, Fuente};

impl VentanaOperacion<'_> {
    /// Las marcas del árbol, a la derecha de cada página: ✓ si se editó, ⊘ si no aplica.
    pub(super) fn dibujar_marcas(&self, s: &Surface, p: &Paleta) {
        let verde = Rgb::new(80, 190, 110);
        for (k, (pg, _)) in PAGINAS.iter().enumerate() {
            let r = self.rect_pagina(k);
            let (cx, cy) = (r.right() as i32 - 16, r.centro().y);
            if !self.aplica(*pg) {
                s.stroke_rounded_rect(Rect::new(cx - 7, cy - 7, 14, 14), 7, 2, p.destructivo);
                s.draw_line(cx - 4, cy + 4, cx + 4, cy - 4, p.destructivo);
            } else if self.editada(*pg) {
                crate::iconos::ACEPTAR.dibujar(s, cx, cy, 14, verde, verde);
            }
        }
    }

    /// Lo de la página elegida que es dibujo.
    pub(super) fn dibujar_dibujos(&self, s: &Surface, p: &Paleta, dib: &Dibujo) {
        if !self.aplica(self.pagina) {
            return;
        }
        match self.pagina {
            Pagina::EntradaSalida => self.dibujar_esquema_guias(s, p, &self.op().op.contorno.entrada_salida),
            Pagina::Geometria => self.dibujar_agujeros(s, p, dib),
            Pagina::Enlace => self.dibujar_alturas(s, p),
            Pagina::Vista => self.dibujar_recorrido(s, p, dib),
            _ => {}
        }
    }

    /// Esquema en vivo: la pared, el recorrido y la entrada y la salida con sus medidas.
    fn dibujar_esquema_guias(&self, s: &Surface, p: &Paleta, es: &cam_biblioteca::generador::EntradaSalida) {
        let x0 = self.rect_campo_texto(23).right() as i32 + 140;
        let marco = Rect::new(x0, self.area.y + 96, (self.area.right() as i32 - 16 - x0).max(0) as u32, 250);
        if marco.w < 160 {
            return;
        }
        s.fill_rounded_rect(marco, 8, p.vista);
        // Puntos de cada guía (en mm, la pared sobre y = 0, lo descartado arriba).
        let mut pts = [[(Q64::CERO, Q64::CERO); 24]; 2];
        let mut np = [0usize; 2];
        let medio = Q64::de_entero(8);
        for (k, g) in [es.entrada, es.salida].iter().enumerate() {
            let entrada = k == 0;
            let base = if entrada { -medio } else { medio };
            let (r, th) = (g.radio_arco, g.barrido_arco * Q64::PI / Q64::de_entero(180));
            let mut arco = [(Q64::CERO, Q64::CERO); 17];
            let mut na = 0;
            let (mut ext, mut tan) = ((base, Q64::CERO), (Q64::UNO, Q64::CERO));
            if r > Q64::CERO && th > Q64::CERO {
                // Centro arriba del punto; el arco gira en sentido antihorario.
                let c = (base, r);
                let (a0, a1) = if entrada { (-Q64::PI_2 - th, -Q64::PI_2) } else { (-Q64::PI_2, -Q64::PI_2 + th) };
                for i in 0..=16 {
                    let a = a0 + (a1 - a0) * Q64::de_entero(i) / Q64::de_entero(16);
                    let (sn, cs) = a.sin_cos();
                    arco[na] = (c.0 + r * cs, c.1 + r * sn);
                    na += 1;
                }
                let a = if entrada { a0 } else { a1 };
                let (sn, cs) = a.sin_cos();
                ext = if entrada { arco[0] } else { arco[16] };
                tan = (-sn, cs);
            }
            let l = g.largo_recta;
            let recta = (l > Q64::CERO).then(|| {
                let d = if g.perpendicular { (Q64::CERO, if entrada { -Q64::UNO } else { Q64::UNO }) } else { tan };
                if entrada { ((ext.0 - d.0 * l, ext.1 - d.1 * l), ext) } else { (ext, (ext.0 + d.0 * l, ext.1 + d.1 * l)) }
            });
            let n = &mut np[k];
            if entrada {
                if let Some((a, b)) = recta {
                    pts[k][*n] = a;
                    pts[k][*n + 1] = b;
                    *n += 2;
                }
                for q in &arco[..na] {
                    pts[k][*n] = *q;
                    *n += 1;
                }
            } else {
                for q in &arco[..na] {
                    pts[k][*n] = *q;
                    *n += 1;
                }
                if let Some((a, b)) = recta {
                    pts[k][*n] = a;
                    pts[k][*n + 1] = b;
                    *n += 2;
                }
            }
        }
        // Escala: todo adentro del marco (la pared de −16 a 16 como mínimo).
        let (mut xmin, mut xmax, mut ymin, mut ymax) = (-medio * Q64::de_entero(2), medio * Q64::de_entero(2), -Q64::de_entero(4), Q64::de_entero(4));
        for k in 0..2 {
            for q in &pts[k][..np[k]] {
                xmin = xmin.min(q.0);
                xmax = xmax.max(q.0);
                ymin = ymin.min(q.1);
                ymax = ymax.max(q.1);
            }
        }
        let caja = (xmin, ymin, xmax, ymax);
        let en = |q: (Q64, Q64)| a_pantalla(marco, caja, Punto2::new(q.0, q.1));
        let sm = s.con_recorte(marco);
        // La pieza debajo de la pared.
        let izq = en((xmin, Q64::CERO));
        let der = en((xmax, ymin));
        sm.fill_rect(Rect::new(marco.x, izq.y, marco.w, (der.y.max(izq.y + 20) - izq.y) as u32 + 40), mezclar(p.texto_tenue, p.vista, 60));
        // El recorrido sobre la pared.
        let (a, b) = (en((-medio, Q64::CERO)), en((medio, Q64::CERO)));
        sm.fill_rect(Rect::new(a.x, a.y - 1, (b.x - a.x).max(1) as u32, 3), p.acento);
        let amarillo = Rgb::new(230, 180, 60);
        for k in 0..2 {
            for w in pts[k][..np[k]].windows(2) {
                let (u, v) = (en(w[0]), en(w[1]));
                sm.draw_line(u.x, u.y, v.x, v.y, amarillo);
                sm.draw_line(u.x, u.y + 1, v.x, v.y + 1, amarillo);
            }
            if np[k] > 0 {
                let q = en(pts[k][if k == 0 { 0 } else { np[k] - 1 }]);
                sm.fill_circle(q.x, q.y, 4, amarillo);
            }
        }
        dibujar_texto_con(&sm, marco.x + 10, marco.y + 8, "Lo que se descarta", &Fuente::PEQUENA, p.texto_tenue);
        dibujar_texto_con(&sm, marco.x + 10, marco.bottom() as i32 - 24, "Pieza", &Fuente::PEQUENA, p.texto_tenue);
    }

    /// Los agujeros sobre la pieza: los elegidos con su número de orden.
    fn dibujar_agujeros(&self, s: &Surface, p: &Paleta, dib: &Dibujo) {
        let (v, n, total) = self.candidatos(dib);
        let (_, elegidos) = self.grupo.agujeros_de(self.op());
        let plano = self.rect_plano();
        s.fill_rounded_rect(plano, 8, p.vista);
        let sp = s.con_recorte(plano);
        let caja = dib.caja(&v[..n]);
        if dib.material.0 > Q64::CERO && dib.material.1 > Q64::CERO {
            let a = a_pantalla(plano, caja, Punto2::new(Q64::CERO, dib.material.1));
            let b = a_pantalla(plano, caja, Punto2::new(dib.material.0, Q64::CERO));
            sp.fill_rect(Rect::new(a.x, a.y, (b.x - a.x).max(1) as u32, (b.y - a.y).max(1) as u32), mezclar(p.texto_tenue, p.vista, 40));
            sp.stroke_rect(Rect::new(a.x, a.y, (b.x - a.x).max(1) as u32, (b.y - a.y).max(1) as u32), 1, mezclar(p.texto_tenue, p.vista, 140));
        }
        for (k, q) in v[..n].iter().enumerate() {
            let c = a_pantalla(plano, caja, *q);
            let orden = elegidos.iter().position(|&h| h == huella_punto(*q));
            let hover = self.hover_agujero == Some(k);
            match orden {
                Some(i) => {
                    sp.fill_circle(c.x, c.y, 6, p.acento);
                    let mut t: TextoFijo<8> = TextoFijo::vacio();
                    let _ = write!(t, "{}", i + 1);
                    dibujar_texto_con(&sp, c.x + 8, c.y - 18, t.como_str(), &Fuente::PEQUENA, p.texto);
                }
                None if elegidos.is_empty() => sp.fill_circle(c.x, c.y, 6, mezclar(p.acento, p.vista, 140)),
                None => {
                    sp.fill_circle(c.x, c.y, 6, p.texto_tenue);
                    sp.fill_circle(c.x, c.y, 5, p.vista);
                }
            }
            if hover {
                sp.fill_circle(c.x, c.y, 3, p.texto);
            }
        }
        if total == 0 {
            dibujar_texto_con(&sp, plano.x + 12, plano.y + 10, "Esta geometría no tiene agujeros (círculos o puntos).", &Fuente::PEQUENA, p.texto_tenue);
        } else if total > n {
            let mut t: TextoFijo<96> = TextoFijo::vacio();
            let _ = write!(t, "Se ven los primeros {n} de {total}.");
            dibujar_texto_con(&sp, plano.x + 12, plano.bottom() as i32 - 24, t.como_str(), &Fuente::PEQUENA, p.texto_tenue);
        }
    }

    /// La vista previa: el material y el recorrido desde arriba, los cortes en el acento y los
    /// rápidos tenues; debajo, el error o que no entró todo.
    fn dibujar_recorrido(&self, s: &Surface, p: &Paleta, dib: &Dibujo) {
        let plano = self.rect_previa();
        s.fill_rounded_rect(plano, 8, p.vista);
        let sp = s.con_recorte(plano);
        let mut caja = (Q64::CERO, Q64::CERO, Q64::UNO, Q64::UNO);
        for (k, t) in dib.recorrido.iter().enumerate() {
            let c = super::caja_de(&[t.a, t.b]);
            caja = if k == 0 { c } else { (caja.0.min(c.0), caja.1.min(c.1), caja.2.max(c.2), caja.3.max(c.3)) };
        }
        if dib.material.0 > Q64::CERO && dib.material.1 > Q64::CERO {
            let m = (Q64::CERO, Q64::CERO, dib.material.0, dib.material.1);
            caja = if dib.recorrido.is_empty() { m } else { (caja.0.min(m.0), caja.1.min(m.1), caja.2.max(m.2), caja.3.max(m.3)) };
            let a = a_pantalla(plano, caja, Punto2::new(Q64::CERO, dib.material.1));
            let b = a_pantalla(plano, caja, Punto2::new(dib.material.0, Q64::CERO));
            let r = Rect::new(a.x, a.y, (b.x - a.x).max(1) as u32, (b.y - a.y).max(1) as u32);
            sp.fill_rect(r, mezclar(p.texto_tenue, p.vista, 40));
            sp.stroke_rect(r, 1, mezclar(p.texto_tenue, p.vista, 140));
        }
        let rapido = mezclar(p.texto_tenue, p.vista, 120);
        // Primero los rápidos, así los cortes quedan encima.
        for corte in [false, true] {
            for t in dib.recorrido.iter().filter(|t| t.rapido != corte) {
                let (a, b) = (a_pantalla(plano, caja, t.a), a_pantalla(plano, caja, t.b));
                sp.draw_line(a.x, a.y, b.x, b.y, if corte { p.acento } else { rapido });
            }
        }
        let aviso = if dib.recorrido.is_empty() && dib.aviso_recorrido.is_empty() { "Esta operación no tiene recorrido." } else { dib.aviso_recorrido };
        if !aviso.is_empty() {
            let color = if dib.recorrido.is_empty() { p.destructivo } else { p.texto_tenue };
            dibujar_texto_con(&sp, plano.x + 12, plano.bottom() as i32 - 24, aviso, &Fuente::PEQUENA, color);
        }
    }

    /// El dibujo de las alturas: la herramienta y una línea por altura.
    fn dibujar_alturas(&self, s: &Surface, p: &Paleta) {
        // El dibujo de las alturas: la herramienta y una línea por altura.
        let (ea, prof) = self.grupo.enlace_absoluto(self.indice);
        let x0 = self.rect_modo(0).right() as i32 + 30;
        let dib = Rect::new(x0, self.area.y + 74, (self.area.right() as i32 - 20 - x0).max(0) as u32, 5 * 46);
        if dib.w < 140 {
            return;
        }
        let retiro = ea.retiro.unwrap_or(self.grupo.stock.z_seguro);
        let fondo = ea.tope - match prof {
            Profundidad::Fija(d) => d,
            Profundidad::Pasante => Q64::de_entero(20),
        };
        let arriba = ea.despeje.unwrap_or(retiro).max(retiro) + Q64::UNO;
        let abajo = fondo - Q64::UNO;
        let rango = (arriba - abajo).max(Q64::UNO);
        let y_de = |z: Q64| dib.y + ((arriba - z) / rango * Q64::de_entero(dib.h as i64)).redondear() as i32;
        // Material.
        let yt = y_de(ea.tope);
        s.fill_rect(Rect::new(dib.x, yt, dib.w / 2, (dib.bottom() as i32 - yt).max(0) as u32), mezclar(p.texto_tenue, p.fondo, 70));
        // Herramienta.
        let xh = dib.x + dib.w as i32 / 4;
        s.fill_rect(Rect::new(xh - 5, dib.y, 10, (y_de(fondo) - dib.y).max(0) as u32), mezclar(p.acento, p.fondo, 120));
        let linea = |z: Q64, nombre: &str, color: Rgb| {
            let y = y_de(z);
            s.fill_rect(Rect::new(dib.x, y, dib.w * 2 / 3, 1), color);
            let mut t: TextoFijo<48> = TextoFijo::vacio();
            let _ = write!(t, "{nombre} {}", q(z).como_str());
            dibujar_texto_con(s, dib.x + dib.w as i32 * 2 / 3 + 6, y - 9, t.como_str(), &Fuente::PEQUENA, color);
        };
        if let Some(d) = ea.despeje {
            linea(d, "Despeje", p.texto_tenue);
        }
        linea(retiro, "Retiro", p.acento);
        if let Some(pa) = ea.plano_avance {
            linea(pa, "Avance", Rgb::new(230, 180, 60));
        }
        linea(ea.tope, "Tope", p.texto);
        linea(fondo, "Fondo", p.destructivo);
    }
}
