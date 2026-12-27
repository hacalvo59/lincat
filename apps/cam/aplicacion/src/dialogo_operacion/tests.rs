//! Pruebas del diálogo de una operación.

extern crate std;

use super::*;
use crate::diseno::{FuenteMaquinado, Mecanizado};
use crate::gestor::{propuesta_de, TipoMaquina};
use cam_biblioteca::proceso::Proceso;
use cam_biblioteca::proceso::Refrigerante;

const AREA: Rect = Rect::new(0, 0, 1000, 640);

/// Los tensores de las hojas de una ventana de prueba (se devuelven al terminar).
fn tensores() -> &'static mut [TensorWidget] {
    crate::tests::reserva(std::vec![TensorWidget::nuevo(); CAMPOS])
}

fn ventana() -> VentanaOperacion<'static> {
    let b = Biblioteca::de_fabrica();
    let f = propuesta_de(&FuenteMaquinado { trama: None, hoja: 3, k: 1, capa: TextoFijo::de("CORTE 5"), mecanizado: Mecanizado::Vaciado(Q64::de_entero(5)), herr: 0, nombre: TextoFijo::de("Rebaje prof. 5") }, &b);
    let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
    g.sincronizar(&[f], &b).unwrap();
    let mut v = VentanaOperacion::nueva(Teclado::default(), g, tensores());
    v.abrir(&g, 0, Pagina::Tipo);
    v.area = AREA;
    v
}

fn ev(v: &mut VentanaOperacion, e: Evento) -> Option<RespuestaOperacion> {
    v.procesar(&e, AREA, &Biblioteca::de_fabrica(), &Dibujo::VACIO).1
}

/// Un clic entero: llegar, apretar y soltar.
fn clic(v: &mut VentanaOperacion, p: Point2D) -> Option<RespuestaOperacion> {
    ev(v, Evento::MouseMove(p));
    let a = ev(v, Evento::MouseClick(p));
    ev(v, Evento::MouseSuelto(p)).or(a)
}

fn tecla(v: &mut VentanaOperacion, k: u32) -> Option<RespuestaOperacion> {
    let r = ev(v, Evento::TeclaPresionada(k));
    ev(v, Evento::TeclaLiberada(k));
    r
}

/// En la desplegable de `r`: el clic la abre (y le da el foco), Esc la cierra y las flechas
/// cambian la opción.
fn elegir(v: &mut VentanaOperacion, r: Rect, teclas: &[u32]) {
    clic(v, r.centro());
    assert!(v.lista_abierta(), "el clic abre la lista");
    assert_eq!(tecla(v, codigo::ESC), None, "Esc cierra la lista, no el diálogo");
    assert!(!v.lista_abierta());
    assert!(v.enfocar_en(r.centro()), "la desplegable toma el foco");
    for &k in teclas {
        tecla(v, k);
    }
}

/// En la desplegable de `r`, con las flechas hasta que se cumpla `listo`.
fn hasta(v: &mut VentanaOperacion, r: Rect, listo: impl Fn(&VentanaOperacion) -> bool) {
    elegir(v, r, &[]);
    for k in [codigo::ABAJO, codigo::ARRIBA] {
        for _ in 0..16 {
            if listo(v) {
                return;
            }
            tecla(v, k);
        }
    }
    assert!(listo(v), "ninguna opción sirve");
}

#[test]
fn paginas_marcas_y_herramienta() {
    let mut v = ventana();
    assert!(PAGINAS.iter().all(|(p, _)| !v.editada(*p)), "recién abierta, nada editado");
    // Herramienta: la lista muestra las que sirven (fresas) y elegir otra marca la página.
    let t = v.rect_pagina(indice_de(Pagina::Herramienta)).centro();
    clic(&mut v, t);
    assert_eq!(v.pagina, Pagina::Herramienta);
    let b = Biblioteca::de_fabrica();
    let (l, n) = v.lista(&b);
    assert!(n >= 2 && l[..n].iter().all(|&t| b.buscar(t).unwrap().herramienta.corte_lateral == CorteLateral::Si));
    let fila1 = Point2D::new(v.rect_lista().x + 20, v.rect_lista().y + rustgraph_logica::lista::ALTO_FILA as i32 + 10);
    clic(&mut v, fila1);
    assert_eq!(v.op().op.herramienta, l[1]);
    assert!(v.editada(Pagina::Herramienta));
    // Corte (es una cajera): el primer campo recibe el clic donde se dibuja.
    let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
    clic(&mut v, t);
    let c = v.rect_campo_texto(29).centro();
    clic(&mut v, c);
    assert_eq!(v.foco(), Some(29));
    let t = v.rect_pagina(indice_de(Pagina::Herramienta)).centro();
    clic(&mut v, t);
    // Filtro: brocas.
    let f = v.rect_filtro();
    elegir(&mut v, f, &[codigo::ABAJO, codigo::ABAJO]);
    assert!(v.lista(&b).0[..v.lista(&b).1].iter().all(|&t| b.buscar(t).unwrap().herramienta.tipo == TipoHerramienta::Broca));
}

#[test]
fn enlace_y_validacion() {
    let mut v = ventana();
    let t = v.rect_pagina(indice_de(Pagina::Enlace)).centro();
    clic(&mut v, t);
    // Despeje sí, 40.
    let d = v.rect_despeje_si().centro();
    clic(&mut v, d);
    v.poner(4, "40");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.grupo.enlace_absoluto(0).0.despeje, Some(Q64::de_entero(40)));
    assert!(v.editada(Pagina::Enlace));
    // Despeje por debajo del retiro: no.
    v.poner(4, "2");
    assert!(!v.aplicar() && v.error().contains("despeje"));
    v.poner(4, "40");
    // Las asociativas muestran lo que resulta y no se escriben.
    assert_eq!(v.texto(5).como_str(), "5", "retiro = Z seguro del stock");
    assert_eq!(v.texto(8).como_str(), "-5", "fondo = tope − profundidad del maquinado");
    assert!(!v.editable(5) && !v.editable(8));
    let c = v.rect_campo_texto(5).centro();
    clic(&mut v, c);
    assert_ne!(v.foco(), Some(5));
    // Cambiar el modo no hace saltar la altura: retiro absoluto 5, incremental 5.
    let m = v.rect_modo(1);
    elegir(&mut v, m, &[codigo::ARRIBA, codigo::ARRIBA]);
    assert_eq!((v.op().enlace.retiro.modo, v.texto(5).como_str()), (ModoAltura::Absoluto, "5"));
    elegir(&mut v, m, &[codigo::ABAJO]);
    assert_eq!((v.op().enlace.retiro.modo, v.texto(5).como_str()), (ModoAltura::Incremental, "5"));
    assert_eq!(v.grupo.alturas_resueltas(0)[1], Some(Q64::de_entero(5)));
    // Profundidad en modo absoluto Z −8 (baja 8 desde el tope).
    let m = v.rect_modo(4);
    elegir(&mut v, m, &[codigo::ARRIBA, codigo::ARRIBA]); // asociativo → absoluto
    assert_eq!(v.texto(8).como_str(), "-5", "sigue en la misma Z");
    v.poner(8, "-8");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.grupo.enlace_absoluto(0).1, Profundidad::Fija(Q64::de_entero(8)));
    // Profundidad hacia arriba: no.
    v.poner(8, "3");
    assert!(!v.aplicar() && v.error().contains("profundidad"));
    // Incremental: −8 desde el tope baja 8.
    elegir(&mut v, m, &[codigo::ABAJO]);
    assert_eq!(v.op().enlace.profundidad.modo, ModoAltura::Incremental);
    v.poner(8, "-8");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.grupo.enlace_absoluto(0).1, Profundidad::Fija(Q64::de_entero(8)));
    // Refrigerante y Esc.
    v.poner(8, "-8");
    let t = v.rect_pagina(indice_de(Pagina::Refrigerante)).centro();
    clic(&mut v, t);
    // Arranca en «Según el material»; dos más abajo, inundación.
    let r = v.rect_selector();
    elegir(&mut v, r, &[codigo::ABAJO, codigo::ABAJO]);
    assert_eq!(v.op().op.refrigerante, Refrigerante::Inundacion);
    let a = v.rect_boton(true).centro();
    assert_eq!(clic(&mut v, a), Some(RespuestaOperacion::Aceptar));
}

#[test]
fn pagina_de_perforado() {
    let mut v = ventana();
    let i = v.indice;
    v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::Perforado;
    v.original.op.tipo = TipoOperacion::Perforado;
    assert!(v.aplica(Pagina::Corte), "en el perforado, Corte tiene el ciclo");
    let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
    clic(&mut v, t);
    assert_eq!(v.campos_de(Pagina::Corte), [9, 10, 55]);
    // El chaflán de la boca: se escribe siempre; vacío = 0, negativo no.
    assert!(v.editable(55));
    v.poner(55, "-1");
    assert!(!v.aplicar() && v.error().contains("Chaflán"));
    v.poner(55, "0,5");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.perforado.chaflan, Q64::de_fraccion(1, 2));
    v.poner(55, "");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.perforado.chaflan, Q64::CERO);
    // Picoteo (de fábrica): el picoteo se escribe, la espera no aplica.
    assert!(v.editable(9) && !v.editable(10));
    let c = v.rect_campo_texto(10).centro();
    clic(&mut v, c);
    assert_ne!(v.foco(), Some(10));
    // Ciclo siguiente: rompevirutas; picoteo 1,5.
    let ciclo = v.rect_ciclo();
    elegir(&mut v, ciclo, &[codigo::ABAJO]);
    assert_eq!(v.op().op.perforado.ciclo, CicloPerforado::Rompevirutas);
    v.poner(9, "1,5");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.perforado.picoteo, Q64::de_fraccion(3, 2));
    assert!(v.editada(Pagina::Corte));
    // Retorno, orden y compensación de punta.
    for r in [v.rect_retorno(), v.rect_orden()] {
        elegir(&mut v, r, &[codigo::ABAJO]);
    }
    let c = v.rect_comp_punta().centro();
    clic(&mut v, c);
    let f = v.op().op.perforado;
    assert!(f.retorno_r && f.comp_punta && f.orden == cam_biblioteca::proceso::OrdenPuntos::Cercano);
    // Dando toda la vuelta a los ciclos hasta «con espera»: la espera se escribe.
    hasta(&mut v, ciclo, |v| v.op().op.perforado.ciclo == CicloPerforado::Espera);
    assert!(v.editable(10) && !v.editable(9));
    v.poner(10, "x");
    assert!(!v.aplicar() && v.error().contains("Espera"));
    v.poner(10, "0.4");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.perforado.espera, Q64::de_fraccion(2, 5));
}

#[test]
fn geometria_del_perforado_a_mano_y_de_otra_operacion() {
    use cam_biblioteca::contorno::Figura;
    use cam_biblioteca::nombre::Nombre;
    let b = Biblioteca::de_fabrica();
    let f = |k: u16, capa: &str| propuesta_de(&FuenteMaquinado { trama: None, hoja: 3, k, capa: TextoFijo::de(capa), mecanizado: Mecanizado::Vaciado(Q64::de_entero(5)), herr: 0, nombre: TextoFijo::de(capa) }, &b);
    let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
    g.sincronizar(&[f(1, "A"), f(2, "B")], &b).unwrap();
    for i in 0..2 {
        g.op_mut(i).unwrap().op.tipo = TipoOperacion::Perforado;
    }
    // Tres círculos en A (en fila) y un punto en B.
    let circulo = |x: i64, capa: &str| Elemento { figura: Figura::Arco { c: Punto2::de_enteros(x, 10), r: Q64::de_entero(2), ang: Q64::CERO, barrido: Q64::TAU }, capa: Nombre::nuevo(capa), entidad: 0 };
    let elementos = [circulo(0, "A"), circulo(50, "A"), circulo(100, "A")];
    let puntos = [PuntoCapa { p: Punto2::de_enteros(30, 30), capa: Nombre::nuevo("B") }];
    let dib = Dibujo { elementos: &elementos, puntos: &puntos, material: (Q64::de_entero(120), Q64::de_entero(60)), ..Dibujo::VACIO };
    let mut v = VentanaOperacion::nueva(Teclado::default(), g, tensores());
    v.abrir(&g, 0, Pagina::Geometria);
    let area = Rect::new(0, 0, 1000, 640);
    v.area = area;
    let clic = |v: &mut VentanaOperacion, p: Point2D| {
        v.procesar(&Evento::MouseMove(p), area, &b, &dib);
        let r = v.procesar(&Evento::MouseClick(p), area, &b, &dib).1;
        v.procesar(&Evento::MouseSuelto(p), area, &b, &dib).1.or(r)
    };
    let tecla = |v: &mut VentanaOperacion, k: u32| {
        v.procesar(&Evento::TeclaPresionada(k), area, &b, &dib);
        v.procesar(&Evento::TeclaLiberada(k), area, &b, &dib);
    };
    assert!(v.aplica(Pagina::Geometria));
    let (pv, n, total) = v.candidatos(&dib);
    assert_eq!((n, total), (3, 3));
    let en = |v: &VentanaOperacion, k: usize| a_pantalla(v.rect_plano(), dib.caja(&pv[..n]), pv[k]);
    // Elegir el tercero y después el primero: se perforan en ese orden.
    let (c2, c0) = (en(&v, 2), en(&v, 0));
    clic(&mut v, c2);
    clic(&mut v, c0);
    assert_eq!(v.op().agujeros.elegidos(), [huella_punto(pv[2]), huella_punto(pv[0])]);
    assert!(v.editada(Pagina::Geometria));
    // Otro clic lo saca.
    clic(&mut v, c2);
    assert_eq!(v.op().agujeros.elegidos(), [huella_punto(pv[0])]);
    // «Elegir todos para quitar»: los tres en el orden del dibujo; «Todos»: vuelve a todos.
    let z = v.rect_agujeros_en_orden().centro();
    clic(&mut v, z);
    assert_eq!(v.op().agujeros.n, 3);
    let z = v.rect_agujeros_todos().centro();
    clic(&mut v, z);
    assert_eq!(v.op().agujeros.n, 0);
    // La segunda toma los agujeros de la primera, y vuelve a los suyos.
    clic(&mut v, c0);
    v.abrir(&v.grupo.clone(), 1, Pagina::Geometria);
    assert_eq!(v.candidatos(&dib).2, 1, "la B tiene un agujero");
    let z = v.rect_agujeros_de().centro();
    clic(&mut v, z);
    tecla(&mut v, codigo::ESC);
    assert!(v.enfocar_en(z));
    tecla(&mut v, codigo::ABAJO);
    assert_eq!(v.op().agujeros.de, Some(v.grupo.ops()[0].origen));
    assert_eq!(v.candidatos(&dib).2, 3, "ahora ve los de A");
    assert_eq!(v.grupo.agujeros_de(v.op()).1.len(), 1, "y la elección de A");
    // Con agujeros de otra, un clic en el plano no elige nada.
    let c = a_pantalla(v.rect_plano(), dib.caja(&pv[..n]), pv[1]);
    clic(&mut v, c);
    assert_eq!(v.op().agujeros.n, 0);
    clic(&mut v, z);
    tecla(&mut v, codigo::ESC);
    assert!(v.enfocar_en(z));
    tecla(&mut v, codigo::ARRIBA);
    assert_eq!(v.op().agujeros.de, None, "después de las otras, vuelve a «Esta operación»");
}

#[test]
fn pagina_de_corte_del_contorno() {
    let mut v = ventana();
    let i = v.indice;
    v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::ContornoExterior;
    v.original.op.tipo = TipoOperacion::ContornoExterior;
    let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
    clic(&mut v, t);
    assert_eq!(v.campos_de(Pagina::Corte).len(), 12, "puentes, 9 del contorno, ancho y punta del chaflán");
    // Clic en un campo de la segunda columna lo enfoca.
    let c = v.rect_campo_texto(14).centro();
    clic(&mut v, c);
    assert_eq!(v.foco(), Some(14));
    for (k, t) in [(11, "0,2"), (12, "1"), (13, "2"), (14, "3"), (15, "1"), (16, "0.5"), (17, "1.5"), (18, "2"), (19, "0.25")] {
        v.poner(k, t);
    }
    let c = v.rect_solo_al_fondo().centro();
    clic(&mut v, c);
    assert!(v.aplicar(), "{}", v.error());
    let c = v.op().op.contorno;
    assert_eq!((c.pasadas_desbaste, c.pasadas_acabado, c.pasadas_z_acabado), (2, 1, 2));
    assert_eq!((c.sobremetal_pared, c.paso_z_acabado), (Q64::de_fraccion(1, 5), Q64::de_fraccion(1, 4)));
    assert!(c.acabado_solo_al_fondo && v.editada(Pagina::Corte));
    // Lo que no vale.
    for (k, t, error) in [(13, "0", "al menos una"), (13, "x", "número entero"), (14, "0", "separación"), (18, "1", ""), (13, "16", "Demasiadas")] {
        let previo: TextoFijo<32> = TextoFijo::de(v.texto(k).como_str());
        v.poner(k, t);
        if k == 18 {
            v.poner(19, "0");
        }
        assert!(!v.aplicar() && v.error().contains(error), "{k}={t}: {}", v.error());
        v.poner(k, previo.como_str());
        v.poner(19, "0.25");
    }
    assert!(v.aplicar(), "{}", v.error());
}

#[test]
fn pagina_de_entrada_y_salida() {
    let mut v = ventana();
    let i = v.indice;
    v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::ContornoExterior;
    v.original.op.tipo = TipoOperacion::ContornoExterior;
    assert!(v.aplica(Pagina::EntradaSalida));
    let t = v.rect_pagina(indice_de(Pagina::EntradaSalida)).centro();
    clic(&mut v, t);
    assert_eq!(v.pagina, Pagina::EntradaSalida);
    let c = v.rect_campo_texto(21).centro();
    clic(&mut v, c);
    assert_eq!(v.foco(), Some(21));
    for (k, t) in [(20, "5"), (21, "4"), (22, "90"), (26, "1,5")] {
        v.poner(k, t);
    }
    let c = v.rect_perpendicular(0).centro();
    clic(&mut v, c);
    let c = v.rect_copiar_entrada().centro();
    clic(&mut v, c);
    assert!(v.aplicar(), "{}", v.error());
    let es = v.op().op.contorno.entrada_salida;
    assert_eq!(es.entrada, es.salida, "la salida igual que la entrada");
    assert!(es.entrada.perpendicular && es.entrada.radio_arco == Q64::de_entero(4) && es.solape == Q64::de_fraccion(3, 2));
    assert!(v.editada(Pagina::EntradaSalida));
    v.poner(22, "200");
    assert!(!v.aplicar() && v.error().contains("180"));
    v.poner(22, "-1");
    assert!(!v.aplicar() && v.error().contains("negativos"));
    // En un vaciado no aplica.
    v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::Vaciado;
    assert!(!v.aplica(Pagina::EntradaSalida));
}

#[test]
fn compensacion_en_el_dialogo() {
    use cam_biblioteca::generador::TipoCompensacion as C;
    let mut v = ventana();
    let i = v.indice;
    v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::ContornoExterior;
    v.original.op.tipo = TipoOperacion::ContornoExterior;
    let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
    clic(&mut v, t);
    let c = v.rect_compensacion();
    elegir(&mut v, c, &[codigo::ABAJO]);
    assert_eq!(v.op().op.contorno.compensacion, C::Control);
    assert!(v.editada(Pagina::Corte) && !v.editada(Pagina::EntradaSalida));
    // Sin rectas de entrada y salida, G41/G42 no se aceptan.
    assert!(!v.aplicar() && v.error().contains("rectas de entrada y de salida"), "{}", v.error());
    v.poner(20, "5");
    v.poner(23, "5");
    assert!(v.aplicar(), "{}", v.error());
    // La vuelta entera vuelve a la computadora.
    elegir(&mut v, c, &[codigo::ARRIBA, codigo::ARRIBA, codigo::ARRIBA, codigo::ARRIBA]);
    assert_eq!(v.op().op.contorno.compensacion, C::Computadora);
}

#[test]
fn esquinas_en_el_dialogo() {
    use cam_biblioteca::generador::Esquinas as E;
    let mut v = ventana();
    let i = v.indice;
    v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::ContornoExterior;
    v.original.op.tipo = TipoOperacion::ContornoExterior;
    let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
    clic(&mut v, t);
    assert_eq!(v.op().op.contorno.esquinas, E::Todas, "de fábrica, todas redondeadas");
    // El desplegable no tapa la compensación ni el paso Z.
    let (e, c, z) = (v.rect_esquinas(), v.rect_compensacion(), v.rect_campo_texto(17));
    assert!(e.y > c.bottom() as i32 && e.x > z.right() as i32);
    elegir(&mut v, e, &[codigo::ABAJO]);
    assert_eq!(v.op().op.contorno.esquinas, E::Agudas);
    elegir(&mut v, e, &[codigo::ABAJO]);
    assert_eq!(v.op().op.contorno.esquinas, E::Ninguna);
    assert!(v.editada(Pagina::Corte));
    assert!(v.aplicar(), "{}", v.error());
    elegir(&mut v, e, &[codigo::ARRIBA, codigo::ARRIBA]);
    assert_eq!(v.op().op.contorno.esquinas, E::Todas);
}

#[test]
fn chaflan_en_el_dialogo() {
    let mut v = ventana();
    let i = v.indice;
    v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::ContornoExterior;
    v.original.op.tipo = TipoOperacion::ContornoExterior;
    let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
    clic(&mut v, t);
    assert!(!v.editable(27), "sin chaflán, el ancho no se escribe");
    let c = v.rect_chaflan().centro();
    clic(&mut v, c);
    assert!(v.editable(27) && v.editable(28));
    let a = v.rect_campo_texto(27).centro();
    clic(&mut v, a);
    assert_eq!(v.foco(), Some(27));
    v.poner(27, "1,5");
    v.poner(28, "0.3");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.contorno.chaflan, Some(cam_biblioteca::proceso::Chaflan { ancho: Q64::de_fraccion(3, 2), punta: Q64::de_fraccion(3, 10) }));
    assert!(v.editada(Pagina::Corte));
    v.poner(27, "0");
    assert!(!v.aplicar() && v.error().contains("ancho"));
    // Otro clic lo saca.
    clic(&mut v, c);
    assert_eq!(v.op().op.contorno.chaflan, None);
    assert_ne!(v.foco(), Some(27));
}

#[test]
fn pagina_de_corte_de_la_cajera() {
    let mut v = ventana(); // la operación de fábrica es un vaciado
    assert_eq!(v.op().op.tipo, TipoOperacion::Vaciado);
    let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
    clic(&mut v, t);
    assert_eq!(v.campos_de(Pagina::Corte), [29, 30, 31, 32, 33, 34, 35, 36, 37, 41, 42, 54]);
    // El ángulo de las filas (zigzag): una coma vale; mal escrito, se dice; vacío es 0.
    v.poner(54, "abc");
    assert!(!v.aplicar() && v.error().contains("Ángulo"), "{}", v.error());
    v.poner(54, "22,5");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.cajera.opciones.angulo, Q64::de_fraccion(45, 2));
    v.poner(54, "");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.cajera.opciones.angulo, Q64::CERO);
    v.poner(54, "30");
    assert!(v.aplicar(), "{}", v.error());
    use cam_biblioteca::generador::EstrategiaCajera as E;
    let e = v.rect_estrategia();
    hasta(&mut v, e, |v| v.op().op.cajera.opciones.estrategia == E::UnSentido);
    assert!(v.campos_de(Pagina::Corte).contains(&54), "un sentido también lleva ángulo");
    hasta(&mut v, e, |v| v.op().op.cajera.opciones.estrategia == E::Espiral);
    assert_eq!(v.op().op.cajera.opciones.estrategia, E::Espiral);
    // En espiral no hay filas: el campo no se ve y lo escrito no se lee (queda el ángulo de antes).
    assert!(!v.campos_de(Pagina::Corte).contains(&54));
    v.poner(54, "abc");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.cajera.opciones.angulo, Q64::de_entero(30));
    let d = v.rect_de_adentro().centro();
    clic(&mut v, d);
    assert!(!v.op().op.cajera.opciones.de_adentro, "de fábrica de adentro; el clic lo saca");
    let c = v.rect_campo_texto(37).centro();
    clic(&mut v, c);
    assert_eq!(v.foco(), Some(37));
    for (k, t) in [(29, "0,3"), (30, "0.5"), (31, "2"), (32, "2"), (33, "0.5"), (34, "1.5"), (35, "1"), (36, "0.25"), (37, "2")] {
        v.poner(k, t);
    }
    let f = v.rect_solo_al_fondo_cajera().centro();
    clic(&mut v, f);
    assert!(v.aplicar(), "{}", v.error());
    let cj = v.op().op.cajera;
    assert_eq!((cj.opciones.acabados, cj.pasadas_z_acabado, cj.opciones.helice), (2, 1, Q64::de_entero(2)));
    assert!(cj.opciones.acabado_solo_al_fondo && v.editada(Pagina::Corte));
    v.poner(33, "0");
    assert!(!v.aplicar() && v.error().contains("separación"));
    v.poner(33, "0.5");
    v.poner(32, "x");
    assert!(!v.aplicar() && v.error().contains("entero"));
}

#[test]
fn pagina_de_corte_del_planeado() {
    let mut v = ventana();
    let i = v.indice;
    v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::Planeado;
    v.original.op.tipo = TipoOperacion::Planeado;
    let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
    clic(&mut v, t);
    assert_eq!(v.campos_de(Pagina::Corte), [38, 39, 40]);
    let e = v.rect_estrategia();
    elegir(&mut v, e, &[codigo::ABAJO]);
    assert!(v.op().op.planeado.un_sentido);
    let c = v.rect_campo_texto(40).centro();
    clic(&mut v, c);
    assert_eq!(v.foco(), Some(40));
    for (k, t) in [(38, "4"), (39, "2,5"), (40, "6")] {
        v.poner(k, t);
    }
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.planeado, cam_biblioteca::proceso::ParamPlaneado { paso: Q64::de_entero(4), sobrepaso: Q64::de_fraccion(5, 2), extension: Q64::de_entero(6), un_sentido: true });
    assert!(v.editada(Pagina::Corte));
    v.poner(39, "-1");
    assert!(!v.aplicar() && v.error().contains("negativos"));
}

#[test]
fn pagina_de_corte_del_tallado_en_v() {
    let mut v = ventana();
    let i = v.indice;
    v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::TalladoV;
    v.original.op.tipo = TipoOperacion::TalladoV;
    let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
    clic(&mut v, t);
    // Solo el paso lateral (de las vueltas del fondo plano), arriba de todo.
    assert_eq!(v.campos_de(Pagina::Corte), [2]);
    assert_eq!(v.rect_campo_texto(2).y, AREA.y + 118);
    let c = v.rect_campo_texto(2).centro();
    clic(&mut v, c);
    assert_eq!(v.foco(), Some(2));
    v.poner(2, "0,5");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.paso_lateral, Q64::MEDIO);
    assert!(v.editada(Pagina::Corte));
    v.poner(2, "medio");
    assert!(!v.aplicar() && v.error().contains("Paso lateral"));
    // Se elige como tipo en la página Tipo.
    assert!(TIPOS_ELEGIBLES.contains(&TipoOperacion::TalladoV));
}

#[test]
fn remecanizado_toma_el_diametro_de_la_anterior() {
    let b = Biblioteca::de_fabrica();
    let mut g = ventana().grupo;
    // Una segunda cajera, copia de la primera, con la fresa de 3.
    let j = g.copiar_despues(0).unwrap();
    let chica = b.iter().find(|f| f.herramienta.diametro == Q64::de_entero(3)).unwrap().numero_t;
    g.op_mut(j).unwrap().op.herramienta = chica;
    let mut v = VentanaOperacion::nueva(Teclado::default(), g, tensores());
    v.abrir(&g, j, Pagina::Corte);
    let area = Rect::new(0, 0, 1000, 640);
    v.area = area;
    let c = v.rect_de_la_anterior().centro();
    clic(&mut v, c);
    let grande = b.buscar(g.ops()[0].op.herramienta).unwrap().herramienta.diametro;
    assert_eq!(Q64::leer(v.texto(41).como_bytes()), Some(grande));
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.cajera.opciones.remecanizar, grande);
    // En la primera no hay anterior: lo dice.
    v.abrir(&g, 0, Pagina::Corte);
    clic(&mut v, c);
    assert!(v.error().contains("No hay una cajera antes"), "{}", v.error());
}

#[test]
fn tipo_elegido_a_mano_y_pagina_de_rosca() {
    let mut v = ventana();
    assert!(v.puede_cambiar_tipo());
    let t = v.rect_tipo();
    // Vaciado → Ranura (el siguiente en la lista de elegibles).
    elegir(&mut v, t, &[codigo::ABAJO]);
    assert_eq!(v.op().op.tipo, TipoOperacion::Ranura);
    assert!(v.op().tipo_manual && v.editada(Pagina::Tipo));
    // Dando la vuelta hasta la rosca.
    hasta(&mut v, t, |v| v.op().op.tipo == TipoOperacion::FresadoRosca);
    let c = v.rect_pagina(indice_de(Pagina::Corte)).centro();
    clic(&mut v, c);
    assert_eq!(v.campos_de(Pagina::Corte), [43, 45, 46]);
    // Sin paso, no.
    assert!(!v.aplicar() && v.error().contains("paso"), "{}", v.error());
    let f = v.rect_campo_texto(45).centro();
    clic(&mut v, f);
    assert_eq!(v.foco(), Some(45));
    v.poner(43, "12");
    v.poner(45, "1,75");
    v.poner(46, "3");
    for k in 0..2 {
        let cas = v.rect_casilla_rosca(k).centro();
        clic(&mut v, cas);
    }
    assert!(v.aplicar(), "{}", v.error());
    let a = v.op().op.agujeros;
    assert_eq!((a.diametro, a.paso_helice, a.pasadas_rosca, a.rosca_exterior, a.rosca_izquierda), (Q64::de_entero(12), Q64::de_fraccion(7, 4), 3, true, true));
    v.poner(46, "0");
    assert!(!v.aplicar() && v.error().contains("Pasadas"));
    // El planeado no deja elegir el tipo.
    let i = v.indice;
    v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::Planeado;
    assert!(!v.puede_cambiar_tipo());
}


#[test]
fn todas_las_paginas_se_ubican_y_se_dibujan() {
    use rustgraph_render::Surface;
    let b = Biblioteca::de_fabrica();
    let (w, h) = (AREA.w, AREA.h);
    let mut px = std::vec![0u32; (w * h) as usize];
    // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
    let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
    let tipos = [TipoOperacion::Vaciado, TipoOperacion::Perforado, TipoOperacion::ContornoExterior, TipoOperacion::Grabado, TipoOperacion::Planeado, TipoOperacion::FresadoRosca, TipoOperacion::FresadoCircular, TipoOperacion::Relieve, TipoOperacion::TalladoV];
    for tipo in tipos {
        let mut v = ventana();
        let i = v.indice;
        v.grupo.op_mut(i).unwrap().op.tipo = tipo;
        for (pagina, _) in PAGINAS {
            let g = v.grupo;
            v.abrir(&g, i, pagina);
            for pa in [Paleta::oscura(), Paleta::clara()] {
                v.dibujar(&s, &pa, AREA, &b, &Dibujo::VACIO);
            }
            assert_eq!(v.mal_ubicadas(), 0, "{tipo:?} en {pagina:?}");
            // Con CAPTURAS, la imagen de cada página (en el tema claro).
            if let Ok(dir) = std::env::var("CAPTURAS") {
                rustgraph_png::guardar_surface_png(&std::format!("{dir}/operacion_{tipo:?}_{pagina:?}.png"), &s).ok();
            }
            // Lo que se ve tiene algo dibujado (no es un solo color).
            assert!(px.iter().any(|&c| c != px[0]));
            // El ratón quieto no pide dibujar.
            let p = Point2D::new(AREA.x + 30, AREA.bottom() as i32 - 30);
            ev(&mut v, Evento::MouseMove(p));
            assert!(!v.procesar(&Evento::MouseMove(Point2D::new(p.x + 1, p.y)), AREA, &b, &Dibujo::VACIO).0, "{tipo:?} en {pagina:?}");
        }
    }
}

#[test]
fn elegir_con_el_raton_en_la_lista_abierta() {
    let mut v = ventana();
    let t = v.rect_tipo();
    clic(&mut v, t.centro());
    assert!(v.lista_abierta());
    // La primera opción, debajo de la cabeza.
    clic(&mut v, Point2D::new(t.x + 40, t.bottom() as i32 + rustgraph_logica::lista::ALTO_FILA as i32 / 2 + 2));
    assert!(!v.lista_abierta(), "elegir la cierra");
    assert_eq!(v.op().op.tipo, TIPOS_ELEGIBLES[0]);
    assert!(v.editada(Pagina::Tipo));
    // Esc sin lista abierta cierra el diálogo.
    assert_eq!(tecla(&mut v, codigo::ESC), Some(RespuestaOperacion::Cancelar));
}

#[test]
fn tab_recorre_los_campos_de_la_pagina() {
    let mut v = ventana();
    let g = v.grupo;
    v.abrir(&g, 0, Pagina::Corte);
    let campos = v.campos_de(Pagina::Corte);
    tecla(&mut v, codigo::TAB);
    assert_eq!(v.foco(), Some(campos[0]));
    tecla(&mut v, codigo::TAB);
    assert_eq!(v.foco(), Some(campos[1]));
    // Lo escrito va al campo con el foco.
    tecla(&mut v, codigo::TAB);
    let f = v.foco().unwrap();
    v.poner(f, "");
    tecla(&mut v, 2); // «1»
    assert_eq!(v.texto(f).como_str(), "1");
}

#[test]
fn la_lista_de_herramientas_dice_vc_fz_y_comentario() {
    let v = ventana();
    let mut b = Biblioteca::de_fabrica();
    let mut f = *b.buscar(1).unwrap();
    f.corte.vc = Some(Q64::de_entero(226));
    f.corte.fz = Some(Q64::de_fraccion(33, 1000));
    f.comentario = cam_biblioteca::nombre::Nombre::nuevo("metal duro");
    b.reemplazar(1, f).unwrap();
    let o = super::general::opciones(&v, &b);
    let (l, _) = v.lista(&b);
    let k = l.iter().position(|&t| t == 1).unwrap();
    assert_eq!(o.herramientas[k].como_str(), "T1   Fresa plana 6   Ø6   ·   791.34 mm/min   11990 rpm   (Vc 226, fz 0.033)   ·   metal duro");
    // Sin Vc, fz ni comentario, como siempre.
    let k2 = l.iter().position(|&t| t == 2).unwrap();
    assert_eq!(o.herramientas[k2].como_str(), "T2   Fresa plana 3   Ø3   ·   600 mm/min   18000 rpm");
}

#[test]
fn pagina_de_texto_en_el_programa() {
    let mut v = ventana();
    let t = v.rect_pagina(indice_de(Pagina::Texto)).centro();
    clic(&mut v, t);
    assert_eq!(v.pagina, Pagina::Texto);
    assert!(!v.editada(Pagina::Texto));
    // Un clic en el campo «Antes» le da el foco (está donde se dibuja).
    let c = v.rect_campo_texto(48).centro();
    clic(&mut v, c);
    assert_eq!(v.foco(), Some(48));
    v.poner(48, "M0 (dar vuelta la pieza)");
    v.poner(49, "  M1 ");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.texto_antes.como_str(), "M0 (dar vuelta la pieza)");
    assert_eq!(v.op().op.texto_despues.como_str(), "M1", "sin los espacios de los costados");
    assert!(v.editada(Pagina::Texto));
    // Lo que no es G-code se dice y no se toma.
    v.poner(49, "hola mundo");
    assert!(!v.aplicar());
    assert!(v.error().contains("Después de la operación") && v.error().contains("G-code"), "{}", v.error());
    assert_eq!(v.op().op.texto_despues.como_str(), "M1");
    // Más de 64 letras tampoco (no se corta callado).
    v.poner(49, &std::format!("({})", "a".repeat(70)));
    assert!(!v.aplicar() && v.error().contains("64"), "{}", v.error());
    // Vacío: nada.
    v.poner(49, "");
    assert!(v.aplicar(), "{}", v.error());
    assert!(v.op().op.texto_despues.esta_en_blanco());
}

#[test]
fn pagina_del_punto_de_referencia() {
    let mut v = ventana();
    let t = v.rect_pagina(indice_de(Pagina::Referencia)).centro();
    clic(&mut v, t);
    assert_eq!(v.pagina, Pagina::Referencia);
    let c = v.rect_campo_texto(51).centro();
    clic(&mut v, c);
    assert_eq!(v.foco(), Some(51));
    v.poner(50, "-10");
    v.poner(51, "5,5");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.referencia.entrada, Some(motor::q64::Punto2::new(Q64::de_entero(-10), Q64::de_fraccion(11, 2))));
    assert_eq!(v.op().op.referencia.salida, None);
    assert!(v.editada(Pagina::Referencia));
    // Uno solo no: se dice y no se toma.
    v.poner(52, "100");
    assert!(!v.aplicar() && v.error().contains("Salida") && v.error().contains("X e Y"), "{}", v.error());
    assert_eq!(v.op().op.referencia.salida, None);
    v.poner(53, "abc");
    assert!(!v.aplicar() && v.error().contains("medidas"), "{}", v.error());
    v.poner(53, "0");
    assert!(v.aplicar(), "{}", v.error());
    assert_eq!(v.op().op.referencia.salida, Some(motor::q64::Punto2::new(Q64::de_entero(100), Q64::CERO)));
}
