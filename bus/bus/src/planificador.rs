//! **El planificador del bus** (parte 2): un trabajador fijo por núcleo, cada uno atendiendo
//! sus jerarquías de los [`Buzones`].
//!
//! - **Reparto** ([`repartir`]): las jerarquías críticas (0..=`ULTIMA_CRITICA`) van a los
//!   núcleos rápidos, un núcleo físico entero cada trabajador (su gemelo de hyperthreading
//!   no se usa); las livianas, a los eficientes. En una máquina de núcleos iguales, lo
//!   liviano va a los que sobran (o, si no sobra ninguno, comparte con lo crítico).
//! - **Trabajadores** ([`arrancar`]): un hilo por CPU del reparto, fijado a ella. Saca
//!   siempre de su jerarquía más urgente. Los críticos no duermen (giran) y piden tiempo
//!   real; los livianos duermen en un futex hasta que alguien publica.
//! - **Publicar** ([`Planificador::publicar_de`]): al buzón de su jerarquía y despierta a los
//!   dormidos. Hasta `P` productores, cada uno un solo hilo con su número: cada anillo sigue
//!   siendo de un productor y un consumidor (sin cerrojos), y cada jerarquía la atiende un
//!   solo trabajador.
//! - **El ciclo T** ([`Trabajador::ciclo`]): un trabajador crítico con ciclo espera el borde de
//!   cada vuelta (girando), corta los buzones ahí y atiende lo de esa vuelta en un orden fijo
//!   (por productor), sin partir tandas. Cuenta las vueltas, las perdidas (si una se pasó del
//!   período) y el peor atraso al llegar al borde.
//!
//! Todo es fijo: hasta `MAX_TRABAJADORES` trabajadores, sin alloc; el planificador, las pilas
//! y los contextos los da quien llama (`'static`: viven lo que los hilos).

use crate::buzones::{Buzones, JERARQUIAS};
use crate::ciclo::Ciclo;
use crate::Evento;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use kernel::hilo::{self, Hilo};
use kernel::nucleos::{self, TipoNucleo, Topologia};

/// La última jerarquía crítica (0, 1 y 2 son críticas).
pub const ULTIMA_CRITICA: usize = 2;
/// Trabajadores como mucho (uno por jerarquía).
pub const MAX_TRABAJADORES: usize = JERARQUIAS;
/// Prioridad de tiempo real de los críticos (SCHED_FIFO, 1..99).
pub const PRIORIDAD_CRITICA: u32 = 80;

/// A qué CPU va cada jerarquía.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Reparto {
    pub cpu: [u16; JERARQUIAS],
}

impl Reparto {
    /// ¿La jerarquía `j` es crítica?
    pub const fn critica(j: usize) -> bool {
        j <= ULTIMA_CRITICA
    }

    /// Los trabajadores: (CPU, máscara de jerarquías que atiende, ¿crítico?), uno por CPU
    /// distinta. Devuelve cuántos.
    pub fn trabajadores(&self, out: &mut [(u16, u8, bool); MAX_TRABAJADORES]) -> usize {
        let mut n = 0;
        for j in 0..JERARQUIAS {
            let cpu = self.cpu[j];
            match out[..n].iter_mut().find(|t| t.0 == cpu) {
                Some(t) => {
                    t.1 |= 1 << j;
                    t.2 |= Self::critica(j);
                }
                None => {
                    out[n] = (cpu, 1 << j, Self::critica(j));
                    n += 1;
                }
            }
        }
        n
    }
}

/// El reparto con los núcleos dados: `rapidos` y `eficientes` son una CPU por núcleo físico
/// (como [`Topologia::nucleos_enteros`]). Sin ninguno, todo a la CPU 0.
pub fn repartir(rapidos: &[u16], eficientes: &[u16]) -> Reparto {
    let mut cpu = [0u16; JERARQUIAS];
    let (criticas, livianas) = (ULTIMA_CRITICA + 1, JERARQUIAS - ULTIMA_CRITICA - 1);
    // Lo crítico, en los rápidos; si no hay, en los eficientes.
    let para_criticas = if rapidos.is_empty() { eficientes } else { rapidos };
    // Lo liviano, en los eficientes; si no hay, en los rápidos que sobran después de lo
    // crítico; si no sobra ninguno, comparte con lo crítico.
    let sobran = if para_criticas.len() > criticas { &para_criticas[criticas..] } else { &[][..] };
    let para_livianas = if !eficientes.is_empty() && !rapidos.is_empty() {
        eficientes
    } else if !sobran.is_empty() {
        sobran
    } else {
        para_criticas
    };
    for j in 0..criticas {
        cpu[j] = para_criticas.get(j % para_criticas.len().max(1)).copied().unwrap_or(0);
    }
    for k in 0..livianas {
        cpu[criticas + k] = para_livianas.get(k % para_livianas.len().max(1)).copied().unwrap_or(0);
    }
    Reparto { cpu }
}

/// El reparto de esta máquina.
pub fn repartir_maquina(t: &Topologia) -> Reparto {
    let (mut r, mut e) = ([0u16; nucleos::MAX_CPUS], [0u16; nucleos::MAX_CPUS]);
    let nr = t.nucleos_enteros(TipoNucleo::Rendimiento, &mut r);
    let ne = t.nucleos_enteros(TipoNucleo::Eficiencia, &mut e);
    repartir(&r[..nr], &e[..ne])
}

/// Lo que hace un trabajador con cada evento (corre en el hilo del trabajador: sin el TLS de `std`).
pub type Atender = fn(&Evento);

/// El planificador: los buzones, a quién despertar y cuándo parar. Tiene que vivir lo que
/// los hilos (`'static`).
pub struct Planificador<const N: usize, const P: usize = 1> {
    pub buzones: Buzones<N, P>,
    /// Cambia cada vez que se publica: los livianos duermen sobre esta palabra.
    campana: AtomicU32,
    parar: AtomicBool,
    /// Eventos atendidos, por jerarquía (para medir).
    pub atendidos: [AtomicU64; JERARQUIAS],
}

impl<const N: usize, const P: usize> Planificador<N, P> {
    pub const fn nuevo() -> Self {
        Self { buzones: Buzones::nuevos(), campana: AtomicU32::new(0), parar: AtomicBool::new(false), atendidos: [const { AtomicU64::new(0) }; JERARQUIAS] }
    }

    /// Como [`publicar_de`](Self::publicar_de) con el productor 0.
    pub fn publicar(&self, ev: Evento) -> bool {
        self.publicar_de(0, ev)
    }

    /// El productor `p` (un solo hilo) lo deja en su buzón de la jerarquía; despierta a los
    /// dormidos. `false`: ese buzón está lleno (no se descartó nada; hay que reintentar).
    pub fn publicar_de(&self, p: usize, ev: Evento) -> bool {
        let ok = self.buzones.publicar_de(p, ev);
        if ok {
            self.campana.fetch_add(1, Ordering::Release);
            kernel::futex_wake(&self.campana, i32::MAX);
        }
        ok
    }

    /// Pide a los trabajadores que terminen (cuando vacían sus buzones).
    pub fn parar(&self) {
        self.parar.store(true, Ordering::Release);
        self.campana.fetch_add(1, Ordering::Release);
        kernel::futex_wake(&self.campana, i32::MAX);
    }
}

/// Lo que necesita un trabajador (su hilo recibe un puntero a esto).
pub struct Trabajador<const N: usize, const P: usize = 1> {
    pub planificador: &'static Planificador<N, P>,
    pub atender: Atender,
    pub cpu: u16,
    pub mascara: u8,
    pub critico: bool,
    /// Si pudo fijarse a su CPU y, siendo crítico, tomar tiempo real.
    pub fijado: AtomicBool,
    pub tiempo_real: AtomicBool,
    pub hilo: Hilo,
    /// Si es crítico y tiene ciclo, atiende por vueltas de período T.
    pub ciclo: Option<Ciclo>,
    /// Vueltas atendidas, perdidas (se pasaron del período) y el peor atraso al borde (ns).
    pub vueltas: AtomicU64,
    pub perdidas: AtomicU64,
    pub atraso_max_ns: AtomicU64,
}

impl<const N: usize, const P: usize> Trabajador<N, P> {
    pub const fn nuevo(planificador: &'static Planificador<N, P>, atender: Atender) -> Self {
        Self {
            planificador,
            atender,
            cpu: 0,
            mascara: 0,
            critico: false,
            fijado: AtomicBool::new(false),
            tiempo_real: AtomicBool::new(false),
            hilo: Hilo::nuevo(),
            ciclo: None,
            vueltas: AtomicU64::new(0),
            perdidas: AtomicU64::new(0),
            atraso_max_ns: AtomicU64::new(0),
        }
    }
}

/// El trabajo de un crítico con ciclo: vuelta por vuelta.
fn trabajar_por_vueltas<const N: usize, const P: usize>(t: &Trabajador<N, P>, c: &Ciclo) {
    let p = t.planificador;
    let mut k = c.vuelta() + 1;
    loop {
        let atraso = c.esperar_vuelta(k);
        t.atraso_max_ns.fetch_max(atraso, Ordering::Relaxed);
        // Lo de esta vuelta: lo publicado hasta el borde, en orden fijo y sin partir tandas.
        let corte = p.buzones.cortar();
        let mut pendiente = false;
        for j in 0..JERARQUIAS {
            if t.mascara & (1 << j) == 0 {
                continue;
            }
            while let Some(ev) = p.buzones.recibir_del_corte(&corte, j) {
                (t.atender)(&ev);
                p.atendidos[j].fetch_add(1, Ordering::Relaxed);
            }
            pendiente |= p.buzones.pendientes(j) > 0;
        }
        t.vueltas.fetch_add(1, Ordering::Relaxed);
        if p.parar.load(Ordering::Acquire) && !pendiente {
            return;
        }
        // La próxima vuelta; si esta se pasó del período, las que no se atendieron se cuentan.
        let siguiente = k + 1;
        let actual = c.vuelta();
        if actual > siguiente {
            t.perdidas.fetch_add(actual - siguiente, Ordering::Relaxed);
            k = actual;
        } else {
            k = siguiente;
        }
    }
}

fn trabajar<const N: usize, const P: usize>(arg: usize) {
    // SAFETY: `arrancar` pasa un `&'static Trabajador<N, P>`.
    let t = unsafe { &*(arg as *const Trabajador<N, P>) };
    t.fijado.store(nucleos::fijar_en(t.cpu).is_ok(), Ordering::Release);
    if t.critico {
        // Sin permiso (sin CAP_SYS_NICE) no se puede: sigue igual, y queda dicho en `tiempo_real`.
        t.tiempo_real.store(nucleos::prioridad_tiempo_real(PRIORIDAD_CRITICA).is_ok(), Ordering::Release);
    }
    if let (true, Some(c)) = (t.critico, t.ciclo.as_ref()) {
        return trabajar_por_vueltas(t, c);
    }
    let p = t.planificador;
    loop {
        let campana = p.campana.load(Ordering::Acquire);
        let mut hubo = false;
        for j in 0..JERARQUIAS {
            if t.mascara & (1 << j) == 0 {
                continue;
            }
            if let Some(ev) = p.buzones.recibir_de(j) {
                (t.atender)(&ev);
                p.atendidos[j].fetch_add(1, Ordering::Relaxed);
                hubo = true;
                break; // de nuevo desde la más urgente
            }
        }
        if hubo {
            continue;
        }
        if p.parar.load(Ordering::Acquire) {
            return;
        }
        if t.critico {
            core::hint::spin_loop();
        } else {
            kernel::futex_wait(&p.campana, campana);
        }
    }
}

/// Arranca un trabajador por CPU del reparto. `trabajadores` y `pilas` (de al menos
/// `kernel::hilo::PILA_MINIMA` bytes) los da quien llama. Devuelve los que arrancaron (para
/// esperarlos: `t.hilo.esperar()` después de [`Planificador::parar`]).
///
/// # Seguridad
/// `atender` corre en los hilos de los trabajadores: no puede usar el TLS de `std`.
pub unsafe fn arrancar<const N: usize, const P: usize>(reparto: &Reparto, trabajadores: &'static mut [Trabajador<N, P>], pilas: &'static mut [&'static mut [u8]]) -> kernel::Res<&'static [Trabajador<N, P>]> {
    let mut lista = [(0u16, 0u8, false); MAX_TRABAJADORES];
    let n = reparto.trabajadores(&mut lista).min(trabajadores.len()).min(pilas.len());
    for (k, t) in trabajadores.iter_mut().enumerate().take(n) {
        (t.cpu, t.mascara, t.critico) = lista[k];
    }
    let trabajadores: &'static [Trabajador<N, P>] = trabajadores;
    for (t, pila) in trabajadores[..n].iter().zip(pilas.iter_mut()) {
        unsafe { hilo::lanzar(core::mem::take(pila), &t.hilo, trabajar::<N, P>, t as *const Trabajador<N, P> as usize)? };
    }
    Ok(&trabajadores[..n])
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::evento_registro::Evento as Registro;

    #[test]
    fn el_reparto_de_una_maquina_hibrida() {
        // Como un i7-1255U: 2 núcleos rápidos (CPU 0 y 2, con sus gemelos 1 y 3) y 8 eficientes.
        let r = repartir(&[0, 2], &[4, 5, 6, 7, 8, 9, 10, 11]);
        assert_eq!(r.cpu, [0, 2, 0, 4, 5, 6, 7, 8], "lo crítico en los rápidos enteros; lo liviano, en los eficientes");
        let mut t = [(0u16, 0u8, false); MAX_TRABAJADORES];
        let n = r.trabajadores(&mut t);
        assert_eq!(&t[..n], &[(0, 0b101, true), (2, 0b10, true), (4, 1 << 3, false), (5, 1 << 4, false), (6, 1 << 5, false), (7, 1 << 6, false), (8, 1 << 7, false)]);
    }

    #[test]
    fn el_reparto_con_nucleos_iguales_y_con_uno_solo() {
        // 8 núcleos iguales: lo crítico en los tres primeros, lo liviano en los que sobran.
        let r = repartir(&[0, 1, 2, 3, 4, 5, 6, 7], &[]);
        assert_eq!(r.cpu, [0, 1, 2, 3, 4, 5, 6, 7]);
        // 2 iguales: no sobra ninguno, lo liviano comparte.
        assert_eq!(repartir(&[0, 1], &[]).cpu, [0, 1, 0, 0, 1, 0, 1, 0]);
        // Uno solo: todo ahí.
        assert_eq!(repartir(&[3], &[]).cpu, [3; JERARQUIAS]);
        assert_eq!(repartir(&[], &[]).cpu, [0; JERARQUIAS]);
    }

    // Los eventos atendidos, en el hilo de cada trabajador: dónde corrió cada jerarquía.
    static EN_CPU: [AtomicU32; JERARQUIAS] = [const { AtomicU32::new(u32::MAX) }; JERARQUIAS];
    static SUMA: AtomicU64 = AtomicU64::new(0);

    fn atender(ev: &Evento) {
        if let Some(r) = ev.registro() {
            if let Ok(c) = nucleos::cpu_actual() {
                EN_CPU[r.jerarquia() as usize].store(c as u32, Ordering::Release);
            }
            SUMA.fetch_add(r.dato as u64, Ordering::Relaxed);
        }
    }

    #[test]
    fn los_trabajadores_atienden_cada_jerarquia_en_su_nucleo() {
        static P: Planificador<256> = Planificador::nuevo();
        let reparto = repartir_maquina(&Topologia::leer());
        let trabajadores: &'static mut [Trabajador<256>] = std::boxed::Box::leak(std::boxed::Box::new(core::array::from_fn::<_, MAX_TRABAJADORES, _>(|_| Trabajador::nuevo(&P, atender))));
        let pilas: &'static mut [&'static mut [u8]] = std::boxed::Box::leak(std::boxed::Box::new(core::array::from_fn::<_, MAX_TRABAJADORES, _>(|_| std::boxed::Box::leak(std::vec![0u8; 64 * 1024].into_boxed_slice()) as &'static mut [u8])));
        let ts = unsafe { arrancar(&reparto, trabajadores, pilas) }.unwrap();
        assert!(!ts.is_empty());
        // 2 000 paquetes repartidos en las 8 jerarquías: se atienden todos, ninguno se pierde.
        let mut esperado = 0u64;
        for k in 0..2000u64 {
            let ev = Registro::request(1, 0, (k + 1) as u128).con_jerarquia((k % 8) as u8);
            while !P.publicar(ev.into()) {
                core::hint::spin_loop(); // buzón lleno: se reintenta, no se descarta
            }
            esperado += k + 1;
        }
        P.parar();
        for t in ts {
            t.hilo.esperar();
            assert!(t.fijado.load(Ordering::Acquire), "el trabajador de la CPU {} se fijó", t.cpu);
            std::eprintln!("REPARTO CPU {} jerarquías {:08b} crítico {} tiempo real {}", t.cpu, t.mascara, t.critico, t.tiempo_real.load(Ordering::Acquire));
        }
        assert_eq!(SUMA.load(Ordering::Relaxed), esperado, "ninguno se perdió ni se repitió");
        for j in 0..JERARQUIAS {
            assert_eq!(P.atendidos[j].load(Ordering::Relaxed), 250, "jerarquía {j}");
            assert_eq!(EN_CPU[j].load(Ordering::Acquire), reparto.cpu[j] as u32, "la jerarquía {j} corrió en su núcleo");
        }
    }

    // La prueba del ciclo: lo atendido, en orden (productor, tanda, miembro).
    static LOG: [AtomicU64; 4096] = [const { AtomicU64::new(0) }; 4096];
    static N_LOG: AtomicU64 = AtomicU64::new(0);

    fn anotar(ev: &Evento) {
        if let Some(r) = ev.registro() {
            let i = N_LOG.fetch_add(1, Ordering::Relaxed) as usize;
            LOG[i].store(r.dato as u64, Ordering::Relaxed);
        }
    }

    #[test]
    fn dos_productores_por_vueltas_sin_perder_ni_partir_tandas() {
        let Ok(reloj) = kernel::reloj::Reloj::calibrar(10) else { return };
        static P2: Planificador<256, 2> = Planificador::nuevo();
        // Un solo trabajador crítico con ciclo de 200 µs, para la jerarquía 0.
        let reparto = Reparto { cpu: [nucleos::cpu_actual().unwrap_or(0) as u16; JERARQUIAS] };
        let trabajadores: &'static mut [Trabajador<256, 2>] = std::boxed::Box::leak(std::boxed::Box::new([Trabajador::nuevo(&P2, anotar)]));
        let pilas: &'static mut [&'static mut [u8]] = std::boxed::Box::leak(std::boxed::Box::new([std::boxed::Box::leak(std::vec![0u8; 64 * 1024].into_boxed_slice()) as &'static mut [u8]]));
        trabajadores[0].ciclo = Some(crate::ciclo::Ciclo::nuevo(reloj, 200_000));
        let ts = unsafe { arrancar(&reparto, trabajadores, pilas) }.unwrap();
        assert!(ts[0].critico, "la jerarquía 0 es crítica");
        // Dos productores a la vez: 600 tandas de 3 cada uno («sigue otro» en los dos primeros).
        let productores: std::vec::Vec<_> = (0..2u64)
            .map(|p| {
                std::thread::spawn(move || {
                    for g in 0..600u64 {
                        for m in 0..3u64 {
                            let mut ev = Registro::request(1, 0, ((p << 32) | (g << 8) | m) as u128).con_jerarquia(0);
                            if m < 2 {
                                ev = ev.con_control(crate::evento_registro::CONTROL_SIGUE);
                            }
                            while !P2.publicar_de(p as usize, ev.into()) {
                                core::hint::spin_loop(); // lleno: se reintenta
                            }
                        }
                    }
                })
            })
            .collect();
        for h in productores {
            h.join().unwrap();
        }
        P2.parar();
        ts[0].hilo.esperar();
        let n = N_LOG.load(Ordering::Relaxed) as usize;
        assert_eq!(n, 3600, "ninguno se perdió ni se repitió");
        let log: std::vec::Vec<u64> = LOG[..n].iter().map(|x| x.load(Ordering::Relaxed)).collect();
        let partes = |v: u64| (v >> 32, (v >> 8) & 0xFF_FFFF, v & 0xFF);
        let mut proximo = [0u64; 2];
        for (i, &v) in log.iter().enumerate() {
            let (p, g, m) = partes(v);
            // Cada productor, en su orden.
            assert_eq!((g << 8) | m, proximo[p as usize], "productor {p} fuera de orden");
            proximo[p as usize] = if m == 2 { (g + 1) << 8 } else { (g << 8) | (m + 1) };
            // Una tanda nunca queda partida: sus tres miembros van seguidos.
            if m > 0 {
                assert_eq!(partes(log[i - 1]), (p, g, m - 1), "tanda partida en {i}");
            }
        }
        let t = &ts[0];
        std::eprintln!(
            "CICLO 200 µs: {} vueltas, {} perdidas, peor atraso {} ns, tiempo real {}",
            t.vueltas.load(Ordering::Relaxed),
            t.perdidas.load(Ordering::Relaxed),
            t.atraso_max_ns.load(Ordering::Relaxed),
            t.tiempo_real.load(Ordering::Acquire)
        );
        assert!(t.vueltas.load(Ordering::Relaxed) > 0);
    }
}
