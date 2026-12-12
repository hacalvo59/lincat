//! Núcleos de la CPU: topología y afinidad, sin libc.
//!
//! El planificador del bus reparte el trabajo por núcleo, no por hilos sueltos:
//! un trabajador fijo por núcleo, que nunca se mueve. Para eso hace falta saber
//! qué núcleos hay y cómo son:
//!
//! - Las máquinas híbridas (Intel P/E, ARM big.LITTLE) tienen núcleos rápidos y
//!   eficientes: lo pesado va a los rápidos, lo liviano a los eficientes.
//! - Un núcleo físico puede tener dos CPU lógicas (hyperthreading) que comparten
//!   el mismo hardware: un trabajo crítico se queda con el núcleo físico entero.
//!
//! Se lee de `/sys/devices/system/cpu` (y `/sys/devices/cpu_core` en Intel
//! híbridos). Si algo no está, se supone lo más simple: núcleos iguales.

use crate::{check, close, nr, open, read, syscall6, Res, O_CLOEXEC, O_RDONLY};

/// Lo más que se describen (máscara de afinidad de 256 bits).
pub const MAX_CPUS: usize = 256;

/// Para qué sirve mejor un núcleo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoNucleo {
    /// Rápido (P en Intel, «big» en ARM). En una máquina de núcleos iguales, todos.
    Rendimiento,
    /// Eficiente (E en Intel, «LITTLE» en ARM): más lento, para lo liviano.
    Eficiencia,
}

/// Una CPU lógica.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Cpu {
    /// Número de CPU lógica (el que usa la afinidad).
    pub cpu: u16,
    /// Núcleo físico al que pertenece (único en la máquina).
    pub fisico: u16,
    /// La otra CPU lógica del mismo núcleo físico, si tiene.
    pub gemela: Option<u16>,
    /// Frecuencia máxima en kHz (0 si no se sabe).
    pub max_khz: u32,
    pub tipo: TipoNucleo,
}

/// Las CPU de la máquina, en orden de número.
#[derive(Copy, Clone)]
pub struct Topologia {
    cpus: [Cpu; MAX_CPUS],
    n: usize,
}

impl Topologia {
    /// Lee la topología de la máquina. Al menos devuelve una CPU (la 0).
    pub fn leer() -> Topologia {
        let mut t = Topologia { cpus: [Cpu { cpu: 0, fisico: 0, gemela: None, max_khz: 0, tipo: TipoNucleo::Rendimiento }; MAX_CPUS], n: 0 };
        let mut buf = [0u8; 128];
        let mut ruta = Ruta64::nueva();
        let mut lista = [false; MAX_CPUS];
        let hay_lista = leer_lista(b"/sys/devices/system/cpu/present\0", &mut lista);
        for c in 0..MAX_CPUS {
            if hay_lista && !lista[c] {
                continue;
            }
            // core_id solo es único dentro de un paquete: se combina con él.
            let core = leer_num(ruta.cpu(c, b"/topology/core_id\0"), &mut buf);
            if core.is_none() && !hay_lista {
                break; // sin `present`: se para en la primera que falta
            }
            let paquete = leer_num(ruta.cpu(c, b"/topology/physical_package_id\0"), &mut buf).unwrap_or(0);
            let max_khz = leer_num(ruta.cpu(c, b"/cpufreq/cpuinfo_max_freq\0"), &mut buf).unwrap_or(0) as u32;
            let mut hermanas = [false; MAX_CPUS];
            let gemela = if leer_lista(ruta.cpu(c, b"/topology/thread_siblings_list\0"), &mut hermanas) {
                (0..MAX_CPUS).find(|&o| hermanas[o] && o != c).map(|o| o as u16)
            } else {
                None
            };
            let fisico = ((paquete as u32) << 10 | core.unwrap_or(c as u64) as u32) as u16;
            t.cpus[t.n] = Cpu { cpu: c as u16, fisico, gemela, max_khz, tipo: TipoNucleo::Rendimiento };
            t.n += 1;
        }
        if t.n == 0 {
            t.n = 1; // la CPU 0, como mínimo
        }
        t.clasificar();
        t
    }

    /// Rendimiento o eficiencia: por la lista de Intel si está; si no, por la
    /// frecuencia máxima (las de menos que la más rápida son eficientes).
    fn clasificar(&mut self) {
        let mut atom = [false; MAX_CPUS];
        if leer_lista(b"/sys/devices/cpu_atom/cpus\0", &mut atom) {
            for c in &mut self.cpus[..self.n] {
                if atom[c.cpu as usize] {
                    c.tipo = TipoNucleo::Eficiencia;
                }
            }
            return;
        }
        let max = self.cpus[..self.n].iter().map(|c| c.max_khz).max().unwrap_or(0);
        for c in &mut self.cpus[..self.n] {
            // Un 10 % de margen: el turbo de un núcleo no lo vuelve de otra clase.
            if max > 0 && c.max_khz > 0 && c.max_khz * 10 < max * 9 {
                c.tipo = TipoNucleo::Eficiencia;
            }
        }
    }

    pub fn cpus(&self) -> &[Cpu] {
        &self.cpus[..self.n]
    }

    /// Cantidad de núcleos físicos.
    pub fn fisicos(&self) -> usize {
        let mut n = 0;
        for (i, c) in self.cpus().iter().enumerate() {
            if !self.cpus()[..i].iter().any(|o| o.fisico == c.fisico) {
                n += 1;
            }
        }
        n
    }

    /// La primera CPU de cada núcleo físico del tipo pedido (para darle a un
    /// trabajo el núcleo entero), en orden de número. Devuelve cuántas puso.
    pub fn nucleos_enteros(&self, tipo: TipoNucleo, out: &mut [u16]) -> usize {
        let mut n = 0;
        for (i, c) in self.cpus().iter().enumerate() {
            if c.tipo == tipo && !self.cpus()[..i].iter().any(|o| o.fisico == c.fisico) && n < out.len() {
                out[n] = c.cpu;
                n += 1;
            }
        }
        n
    }
}

/// Ruta de `/sys/devices/system/cpu/cpuN/...` armada sin alloc.
struct Ruta64 {
    b: [u8; 96],
}

impl Ruta64 {
    const fn nueva() -> Self {
        Ruta64 { b: [0; 96] }
    }

    fn cpu(&mut self, c: usize, resto: &[u8]) -> &[u8] {
        let base = b"/sys/devices/system/cpu/cpu";
        let mut n = 0;
        for &x in base {
            self.b[n] = x;
            n += 1;
        }
        let mut dig = [0u8; 4];
        let mut k = 0;
        let mut v = c;
        loop {
            dig[k] = b'0' + (v % 10) as u8;
            k += 1;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        while k > 0 {
            k -= 1;
            self.b[n] = dig[k];
            n += 1;
        }
        for &x in resto {
            if n < self.b.len() {
                self.b[n] = x;
                n += 1;
            }
        }
        &self.b[..n]
    }
}

/// Lee un archivo chico entero (termina en 0 la ruta). `None` si no se puede.
fn leer_archivo<'a>(ruta: &[u8], buf: &'a mut [u8]) -> Option<&'a [u8]> {
    let fd = open(ruta, O_RDONLY | O_CLOEXEC).ok()?;
    let n = read(fd, buf);
    let _ = close(fd);
    let n = n.ok()?;
    Some(&buf[..n])
}

/// Un número decimal de un archivo de una línea.
fn leer_num(ruta: &[u8], buf: &mut [u8]) -> Option<u64> {
    let t = leer_archivo(ruta, buf)?;
    let mut v: u64 = 0;
    let mut alguno = false;
    for &x in t {
        match x {
            b'0'..=b'9' => {
                v = v.checked_mul(10)?.checked_add((x - b'0') as u64)?;
                alguno = true;
            }
            b'\n' | b' ' => break,
            _ => return None,
        }
    }
    alguno.then_some(v)
}

/// Una lista de CPU como la de Linux («0-3,8,10-11») a un arreglo de marcas.
fn leer_lista(ruta: &[u8], out: &mut [bool; MAX_CPUS]) -> bool {
    let mut buf = [0u8; 512];
    match leer_archivo(ruta, &mut buf) {
        Some(t) => parsear_lista(t, out),
        None => false,
    }
}

/// «0-3,8,10-11» → marcas. `false` si el texto no es una lista válida.
pub fn parsear_lista(t: &[u8], out: &mut [bool; MAX_CPUS]) -> bool {
    let mut alguno = false;
    let mut i = 0;
    let num = |i: &mut usize| -> Option<usize> {
        let mut v = 0usize;
        let ini = *i;
        while *i < t.len() && t[*i].is_ascii_digit() {
            v = v * 10 + (t[*i] - b'0') as usize;
            *i += 1;
        }
        (*i > ini).then_some(v)
    };
    while i < t.len() && t[i] != b'\n' {
        let Some(a) = num(&mut i) else { return false };
        let mut b = a;
        if i < t.len() && t[i] == b'-' {
            i += 1;
            let Some(x) = num(&mut i) else { return false };
            b = x;
        }
        if b < a {
            return false;
        }
        for c in a..=b.min(MAX_CPUS - 1) {
            out[c] = true;
            alguno = true;
        }
        if i < t.len() && t[i] == b',' {
            i += 1;
        }
    }
    alguno
}

/// Fija el hilo que llama a la CPU `cpu`: desde ahí el sistema solo lo corre en ella.
pub fn fijar_en(cpu: u16) -> Res<()> {
    let mut mascara = [0u64; MAX_CPUS / 64];
    let c = cpu as usize % MAX_CPUS;
    mascara[c / 64] = 1 << (c % 64);
    check(unsafe { syscall6(nr::SCHED_SETAFFINITY, 0, core::mem::size_of_val(&mascara), mascara.as_ptr() as usize, 0, 0, 0) }).map(|_| ())
}

/// Las CPU en las que puede correr el hilo que llama.
pub fn afinidad() -> Res<[u64; MAX_CPUS / 64]> {
    let mut mascara = [0u64; MAX_CPUS / 64];
    check(unsafe { syscall6(nr::SCHED_GETAFFINITY, 0, core::mem::size_of_val(&mascara), mascara.as_mut_ptr() as usize, 0, 0, 0) })?;
    Ok(mascara)
}

/// Vuelve a dejar correr el hilo en las CPU de `mascara` (la de `afinidad()`).
pub fn restaurar_afinidad(mascara: &[u64; MAX_CPUS / 64]) -> Res<()> {
    check(unsafe { syscall6(nr::SCHED_SETAFFINITY, 0, core::mem::size_of_val(mascara), mascara.as_ptr() as usize, 0, 0, 0) }).map(|_| ())
}

/// **Prioridad de tiempo real** para el hilo que llama (política FIFO, `prioridad` de 1 a 99):
/// pasa delante de todo hilo normal y nadie de menor prioridad lo saca. Necesita permiso
/// (root, o un límite `rtprio` en el sistema): si no lo tiene, devuelve el error (EPERM = 1).
pub fn prioridad_tiempo_real(prioridad: u32) -> Res<()> {
    const SCHED_FIFO: usize = 1;
    let parametro: i32 = prioridad.clamp(1, 99) as i32;
    check(unsafe { syscall6(nr::SCHED_SETSCHEDULER, 0, SCHED_FIFO, &parametro as *const i32 as usize, 0, 0, 0) }).map(|_| ())
}

/// **Bloquea en memoria** todo lo del proceso, lo de ahora y lo que venga: nunca se espera a
/// que el sistema traiga una página que falta. Necesita permiso (o un límite `memlock` grande).
pub fn bloquear_memoria() -> Res<()> {
    const MCL_CURRENT: usize = 1;
    const MCL_FUTURE: usize = 2;
    check(unsafe { syscall6(nr::MLOCKALL, MCL_CURRENT | MCL_FUTURE, 0, 0, 0, 0, 0) }).map(|_| ())
}

/// La CPU en la que corre ahora el hilo que llama.
pub fn cpu_actual() -> Res<u16> {
    let mut cpu: u32 = 0;
    check(unsafe { syscall6(nr::GETCPU, &mut cpu as *mut u32 as usize, 0, 0, 0, 0, 0) })?;
    Ok(cpu as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listas_de_cpu() {
        let mut m = [false; MAX_CPUS];
        assert!(parsear_lista(b"0-3,8,10-11\n", &mut m));
        let marcadas: [usize; 7] = [0, 1, 2, 3, 8, 10, 11];
        for c in 0..16 {
            assert_eq!(m[c], marcadas.contains(&c), "cpu {c}");
        }
        let mut m = [false; MAX_CPUS];
        assert!(!parsear_lista(b"", &mut m));
        assert!(!parsear_lista(b"3-1", &mut m));
        assert!(!parsear_lista(b"x", &mut m));
    }

    #[test]
    fn la_topologia_de_esta_maquina() {
        let t = Topologia::leer();
        assert!(!t.cpus().is_empty());
        assert!(t.fisicos() >= 1 && t.fisicos() <= t.cpus().len());
        // Las gemelas son del mismo núcleo físico y se nombran entre sí.
        for c in t.cpus() {
            if let Some(g) = c.gemela {
                let o = t.cpus().iter().find(|o| o.cpu == g).expect("la gemela existe");
                assert_eq!(o.fisico, c.fisico);
                assert_eq!(o.gemela, Some(c.cpu));
            }
        }
        // Hay al menos un núcleo de rendimiento entero.
        let mut out = [0u16; MAX_CPUS];
        assert!(t.nucleos_enteros(TipoNucleo::Rendimiento, &mut out) >= 1);
    }

    #[test]
    fn fijar_el_hilo_a_una_cpu() {
        let antes = afinidad().unwrap();
        // Una CPU en la que el hilo tenga permiso de correr.
        let c = (0..MAX_CPUS).find(|&c| antes[c / 64] >> (c % 64) & 1 == 1).unwrap() as u16;
        fijar_en(c).unwrap();
        assert_eq!(cpu_actual().unwrap(), c);
        let m = afinidad().unwrap();
        assert_eq!(m.iter().map(|w| w.count_ones()).sum::<u32>(), 1);
        restaurar_afinidad(&antes).unwrap();
        assert_eq!(afinidad().unwrap(), antes);
    }
}
