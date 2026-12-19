
use bus::Bus;
use bus::evento_registro::Evento;
use crate::contenido::{Contenido, ErrorContenido};
use crate::logica::ejecutar_logica;
use crate::objeto::{ObjetoUniversal, RegistroObjetos, ACTIVO, CON_MARCO, VISIBLE};
use rustgraph_aspecto::Paleta;
use motor::Rect;
use rustgraph_render::Surface;

// ── Escritorio: el director de orquesta del ecosistema ───────────────
//
// Aloja los ObjetoUniversal (ventanas y objetos de cómputo, un solo registro).
// - Requests: lee registros fijos de su bus, ejecuta la tabla de lógica única
//   sobre el objeto destino y publica la respuesta.
// - Cambios: convierte los bits `sucio` de cada objeto en flags de cambio de
//   capa sobre el bus de dibujo (`publicar_cambios`).

pub struct Escritorio<'a> {
    /// Bus de requests/responses de cómputo.
    pub bus: Bus,
    pub objetos: RegistroObjetos,
    /// La reserva de donde salen las matrices de contenido de los objetos (la da `main`).
    pub contenido: Contenido<'a>,
    activo: Option<u8>,
}

impl<'a> Escritorio<'a> {
    /// Con la reserva de contenido `contenido` (la da `main`).
    pub fn nuevo(contenido: Contenido<'a>) -> Self {
        Self { bus: Bus::nuevo(), objetos: RegistroObjetos::nuevo(), contenido, activo: None }
    }

    /// Sin reserva de contenido (objetos de cómputo y ventanas sin capas de contenido).
    pub fn sin_contenido() -> Escritorio<'static> {
        Escritorio::nuevo(Contenido::vacio())
    }

    /// Crea la capa de contenido `capa` del objeto `id` con `ancho` × `alto` celdas.
    pub fn crear_capa(&mut self, id: u8, capa: u8, ancho: u32, alto: u32) -> Result<(), ErrorContenido> {
        match self.objetos.buscar_mut(id) {
            Some(o) => o.crear_capa(&mut self.contenido, capa, ancho, alto),
            None => Err(ErrorContenido::Capa),
        }
    }

    /// Escribe una celda de la capa `capa` del objeto `id`.
    pub fn poner_celda(&mut self, id: u8, capa: u8, x: u32, y: u32, color: u32) {
        if let Some(o) = self.objetos.buscar_mut(id) {
            o.poner_celda(&mut self.contenido, capa, x, y, color);
        }
    }

    /// Llena la capa `capa` del objeto `id`.
    pub fn llenar_capa(&mut self, id: u8, capa: u8, color: u32) {
        if let Some(o) = self.objetos.buscar_mut(id) {
            o.llenar_capa(&mut self.contenido, capa, color);
        }
    }

    /// Las celdas de la capa `capa` del objeto `id`.
    pub fn capa(&self, id: u8, capa: u8) -> Option<&[u32]> {
        self.objetos.buscar(id)?.capa(&self.contenido, capa)
    }

    /// Registra un objeto (ventana o de cómputo). `false` si no hay lugar o el id existe.
    pub fn registrar(&mut self, o: ObjetoUniversal) -> bool {
        self.objetos.agregar(o)
    }

    pub fn buscar(&self, id: u8) -> Option<&ObjetoUniversal> {
        self.objetos.buscar(id)
    }

    pub fn buscar_mut(&mut self, id: u8) -> Option<&mut ObjetoUniversal> {
        self.objetos.buscar_mut(id)
    }

    /// Objeto activo, si hay.
    pub const fn activo(&self) -> Option<u8> {
        self.activo
    }

    /// El objeto activo, mutable.
    pub fn activo_mut(&mut self) -> Option<&mut ObjetoUniversal> {
        let id = self.activo?;
        self.objetos.buscar_mut(id)
    }

    /// Activa un objeto (o ninguno). El viejo y el nuevo cambian de aspecto:
    /// los dos quedan marcados. `false` si el id no existe.
    pub fn activar(&mut self, id: Option<u8>) -> bool {
        if let Some(n) = id {
            if self.objetos.buscar(n).is_none() {
                return false;
            }
        }
        if let Some(viejo) = self.activo {
            if let Some(o) = self.objetos.buscar_mut(viejo) {
                o.poner_estado(ACTIVO, false);
            }
        }
        self.activo = id;
        if let Some(n) = id {
            if let Some(o) = self.objetos.buscar_mut(n) {
                o.poner_estado(ACTIVO, true);
            }
        }
        true
    }

    /// Cierra un objeto. Si era el activo, no queda ninguno activo.
    pub fn cerrar(&mut self, id: u8) -> bool {
        let Some(o) = self.objetos.buscar_mut(id) else { return false };
        o.cerrar();
        if self.activo == Some(id) {
            self.activar(None);
        }
        true
    }

    /// Objeto bajo el punto (el que se ve encima).
    pub fn en_punto(&self, x: i32, y: i32) -> Option<u8> {
        self.objetos.en_punto(x, y)
    }

    /// Iterador sobre todos los objetos registrados.
    pub fn iter(&self) -> impl Iterator<Item = &ObjetoUniversal> {
        self.objetos.iter()
    }

    /// Cantidad de ventanas con marco visibles.
    pub fn ventanas_visibles(&self) -> usize {
        self.objetos.iter().filter(|o| o.tiene(CON_MARCO) && o.tiene(VISIBLE)).count()
    }

    /// Dibuja todos los objetos con marco.
    pub fn dibujar(&self, s: &Surface, p: &Paleta) {
        self.objetos.dibujar(s, p, &self.contenido);
    }

    // ── Cambios → flags del bus ──────────────────────────────────────

    /// Publica en `bus` un flag por cada capa cambiada de cada objeto y limpia
    /// los bits. Devuelve cuántos flags publicó. Si el bus se llena, lo que no
    /// entró queda marcado en su objeto para la vuelta siguiente: no se pierde.
    pub fn publicar_cambios(&mut self, bus: &Bus) -> u32 {
        let mut n = 0;
        for o in self.objetos.iter_mut() {
            let bits = o.tomar_cambios();
            let mut quedan = 0u8;
            for capa in 0..crate::tabla_ids::N_MATRICES as u8 {
                if bits & (1 << capa) != 0 {
                    if quedan == 0 && bus.publicar_cambio_capa(o.id, capa) {
                        n += 1;
                    } else {
                        quedan |= 1 << capa;
                    }
                }
            }
            o.devolver_cambios(quedan);
        }
        n
    }

    /// Zona a repintar por el flag de un objeto: (donde estaba, donde está).
    pub fn danio_de(&mut self, id: u8) -> Option<(Rect, Rect)> {
        self.objetos.buscar_mut(id).map(|o| o.tomar_danio())
    }

    // ── Cómputo ──────────────────────────────────────────────────────

    /// Procesa un registro fijo. Si es un pedido válido, busca el objeto
    /// destino, ejecuta la tabla de lógica única y publica la respuesta en el
    /// bus. Devuelve el resultado del cálculo si se ejecutó algo.
    pub fn procesar_registro(&self, evento: Evento) -> Option<u32> {
        if !evento.es_request() {
            return None;
        }
        let flags = evento.flags();
        let dato_util = evento.dato as u32;
        if flags == 0 {
            return None;
        }
        // El destino debe existir y estar visible.
        if !self.objetos.buscar(evento.entidad())?.es_visible() {
            return None;
        }
        let resultado = ejecutar_logica(flags, dato_util)?;
        // Si el bus está lleno la respuesta no viaja: el bus lo cuenta en
        // `perdidos()` y quien pidió lo ve; el resultado se devuelve igual.
        let _viajo = self.bus.publicar_registro(Evento::responder(evento, resultado as u128));
        Some(resultado)
    }

    /// Lee un evento de registro del bus, lo procesa y publica la respuesta.
    pub fn procesar_un_evento(&self) -> Option<u32> {
        self.bus.recibir_registro().and_then(|r| self.procesar_registro(r))
    }
}

impl Default for Escritorio<'static> {
    fn default() -> Self {
        Escritorio::sin_contenido()
    }
}

// ── Tests ───────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objeto::ObjetoUniversal;
    use crate::logica::{COMPUTO_ARCO, COMPUTO_LINEA};

    fn armar_request(entidad: u8, matriz: u8, flags: u32, dato: u32) -> Evento {
        Evento::request_con_flags(entidad, matriz, flags, dato as u128)
    }

    #[test]
    fn escritorio_procesa_request_con_linea_y_entidad_registrada() {
        let mut esc = Escritorio::sin_contenido();
        esc.registrar(ObjetoUniversal::calculo(1));

        let raw = armar_request(1, 0, COMPUTO_LINEA, 100);
        let resultado = esc.procesar_registro(raw);
        assert_eq!(resultado, Some(110)); // 100 + 10
    }

    #[test]
    fn escritorio_ignora_evento_de_entidad_no_registrada() {
        let esc = Escritorio::sin_contenido();
        // No hay ninguna entidad registrada
        let raw = armar_request(99, 0, COMPUTO_LINEA, 100);
        let resultado = esc.procesar_registro(raw);
        assert_eq!(resultado, None);
    }

    #[test]
    fn escritorio_publica_respuesta_en_bus_con_entidad() {
        let mut esc = Escritorio::sin_contenido();
        esc.registrar(ObjetoUniversal::calculo(5));
        let raw_req = armar_request(5, 2, COMPUTO_LINEA | COMPUTO_ARCO, 100);
        assert!(esc.bus.publicar_registro(raw_req));

        let resultado = esc.procesar_un_evento();
        assert_eq!(resultado, Some(130)); // 100 + 10 + 20

        // Verificar que hay un Response en el bus
        let resp = esc.bus.recibir_registro().unwrap();
        assert!(resp.es_response());
        assert_eq!(resp.entidad(), 5);
        assert_eq!(resp.matriz(), 2);
        assert_eq!(resp.dato, 130);
    }

    #[test]
    fn escritorio_procesa_varios_eventos_distintas_entidades() {
        let mut esc = Escritorio::sin_contenido();
        esc.registrar(ObjetoUniversal::calculo(10));
        esc.registrar(ObjetoUniversal::calculo(20));

        assert!(esc.bus.publicar_registro(armar_request(10, 0, COMPUTO_LINEA, 100)));
        assert!(esc.bus.publicar_registro(armar_request(20, 1, COMPUTO_LINEA | COMPUTO_ARCO, 100)));

        let r1 = esc.procesar_un_evento();
        let r2 = esc.procesar_un_evento();
        assert_eq!(r1, Some(110));
        assert_eq!(r2, Some(130));
    }

    #[test]
    fn escritorio_entidad_invisible_no_procesa() {
        let mut esc = Escritorio::sin_contenido();
        let mut e = ObjetoUniversal::calculo(7);
        e.cerrar();
        assert!(esc.registrar(e), "registrar debe retornar true");

        // Verificar que la entidad está registrada y es invisible
        let entidad_registrada = esc.buscar(7).expect("entidad 7 debe existir");
        assert!(!entidad_registrada.es_visible(), "entidad 7 debe ser invisible");

        let raw = armar_request(7, 0, COMPUTO_LINEA, 100);
        let evento = raw;
        assert!(evento.es_request(), "debe ser request");
        assert_eq!(evento.entidad(), 7, "entidad debe ser 7");
        assert_eq!(evento.matriz(), 0, "matriz debe ser 0");

        let flags = evento.flags();
        let dato_util = evento.dato as u32;
        assert!(flags != 0, "flags no debe ser cero");
        assert_eq!(dato_util, 100, "dato útil debe ser 100");

        // Verificar que buscar encuentra la entidad con visible=false
        let entidad_buscada = esc.buscar(evento.entidad()).unwrap();
        assert!(!entidad_buscada.es_visible(), "entidad buscada debe ser invisible");

        // Ahora llamar a procesar_registro
        let resultado = esc.procesar_registro(raw);
        assert_eq!(resultado, None, "entidad invisible no debe procesarse");
    }

    #[test]
    fn escritorio_bus_vacio_devuelve_none() {
        let esc = Escritorio::sin_contenido();
        let resultado = esc.procesar_un_evento();
        assert_eq!(resultado, None);
    }

    #[test]
    fn activar_marca_viejo_y_nuevo_y_publica_flags() {
        use motor::Rect;
        let mut esc = Escritorio::sin_contenido();
        esc.registrar(ObjetoUniversal::ventana(10, Rect::new(0, 0, 100, 80), "a"));
        esc.registrar(ObjetoUniversal::ventana(11, Rect::new(200, 0, 100, 80), "b"));
        let bus = Bus::nuevo();
        assert!(esc.activar(Some(10)));
        assert!(esc.activar(Some(11)));
        assert!(!esc.activar(Some(99)));
        // Los dos cambiaron de aspecto: por objeto, la transformación (el orden)
        // y las matrices que cambian al activar (sombra, contenido, resaltado).
        use crate::tabla_ids::id as m;
        assert_eq!(esc.publicar_cambios(&bus), 8);
        let mut vistos = [0u8; 2];
        for _ in 0..8 {
            let ev = bus.recibir_registro().unwrap();
            assert!(ev.es_cambio_capa());
            let k = (ev.entidad() - 10) as usize;
            vistos[k] |= 1 << ev.matriz();
        }
        let esperado = (1 << m::TRANSFORMACION) | (1 << m::SOMBRA) | (1 << m::CONTENIDO) | (1 << m::RESALTADO);
        assert_eq!(vistos, [esperado, esperado]);
        assert_eq!(esc.publicar_cambios(&bus), 0, "los bits se limpian");
        // Cerrar el activo deja sin activo.
        esc.cerrar(11);
        assert_eq!(esc.activo(), None);
    }

    #[test]
    fn evento_responder_preserva_entidad_y_matriz() {
        let req = Evento::request(7, 3, 500);
        let resp = Evento::responder(req, 42);
        assert!(resp.es_response());
        assert_eq!(resp.entidad(), 7);
        assert_eq!(resp.matriz(), 3);
        assert_eq!(resp.dato, 42);
    }

    /// Flujo completo del demo, sin pantalla: dos buffers que se alternan (page
    /// flip), cambios → flags por el bus → daño → repintado SOLO de las zonas
    /// dañadas. Cada frame debe quedar idéntico a redibujar todo desde cero.
    #[test]
    fn repintado_parcial_con_doble_buffer_igual_a_redibujar_todo() {
        extern crate std;
        use crate::objeto::ObjetoUniversal;
        use rustgraph_render::{DanioDoble, Rgb};
        use std::vec;

        const W: u32 = 320;
        const H: u32 = 200;
        let surf = |b: &mut std::vec::Vec<u32>| unsafe { Surface::new(b.as_mut_ptr(), W, H, W, 16, 8, 0) };
        let p = Paleta::oscura();
        let escena = |esc: &Escritorio, s: &Surface| {
            s.clear(Rgb::new(10, 12, 20));
            esc.dibujar(s, &p);
        };

        let reserva = std::vec::Vec::leak(std::vec![0u32; crate::contenido::CELDAS_BLOQUE * 4]);
        let mut esc = Escritorio::nuevo(Contenido::nuevo(reserva));
        esc.registrar(ObjetoUniversal::ventana(10, Rect::new(20, 20, 120, 80), "A"));
        esc.crear_capa(10, 1, 16, 16).unwrap();
        esc.crear_capa(10, 2, 32, 32).unwrap();
        esc.llenar_capa(10, 1, 0x004400);
        esc.poner_celda(10, 2, 5, 5, 0xFFFFFF);
        esc.registrar(ObjetoUniversal::ventana(11, Rect::new(150, 60, 120, 90), "B"));
        esc.registrar(ObjetoUniversal::calculo(1));
        esc.activar(Some(10));
        esc.publicar_cambios(&Bus::nuevo()); // el estado inicial no es un cambio
        for id in [10, 11] {
            esc.danio_de(id);
        }

        let bus = Bus::nuevo();
        let mut bufs = [vec![0x00FF00FFu32; (W * H) as usize], vec![0x0000FFFFu32; (W * H) as usize]];
        let mut trasero = 0;
        let mut danio = DanioDoble::nuevo(Rect::new(0, 0, W, H));

        // Cada paso es un cambio distinto de capa 0 o de contenido.
        let pasos: [fn(&mut Escritorio); 9] = [
            |_| {},                                                     // frame inicial
            |e| e.buscar_mut(10).unwrap().mover(60, 30),                // mover (capa 0)
            |e| { e.activar(Some(11)); },                               // activar otra
            |e| e.buscar_mut(11).unwrap().rotar(motor::q64::Q64::de_fraccion(1, 4)),               // rotar con cuaternión
            |e| e.llenar_capa(10, 1, 0x880000),                         // contenido (capa 1)
            |e| e.buscar_mut(11).unwrap().escalar(motor::q64::Q64::de_fraccion(5, 4)),       // escalar
            |e| e.buscar_mut(10).unwrap().minimizar(),                  // minimizar
            |_| {},                                                     // sin cambios
            |e| { e.cerrar(11); },                                      // cerrar
        ];
        for (n, paso) in pasos.iter().enumerate() {
            paso(&mut esc);
            esc.publicar_cambios(&bus);
            while let Some(ev) = bus.recibir_registro() {
                assert!(ev.es_cambio_capa());
                let (antes, ahora) = esc.danio_de(ev.entidad()).unwrap();
                danio.marcar(antes);
                danio.marcar(ahora);
            }
            if !danio.hay_cambios() {
                continue; // sin daño no hay dibujo ni present: la pantalla sigue igual
            }
            {
                let s = surf(&mut bufs[trasero]);
                for r in danio.a_pintar().rects() {
                    escena(&esc, &s.con_recorte(*r));
                }
            }
            let mut referencia = vec![0u32; (W * H) as usize];
            escena(&esc, &surf(&mut referencia));
            assert!(bufs[trasero] == referencia, "el frame {n} difiere de redibujar todo");
            // present: el trasero pasa a verse y el otro queda detrás.
            trasero = 1 - trasero;
            danio.tras_present();
        }
    }
}
