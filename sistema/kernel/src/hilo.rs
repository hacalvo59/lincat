//! **Hilos sin libc**: `clone` con la memoria compartida y una pila propia (la da quien
//! llama: sin alloc). Son los trabajadores del planificador del bus: uno fijo por núcleo
//! (`nucleos::fijar_en` desde adentro del hilo).
//!
//! El hilo arranca en su pila nueva: saca de ahí la función y su argumento, la llama y al
//! volver termina solo ese hilo (`exit`, no `exit_group`). El kernel pone en 0 la palabra
//! `Hilo::vivo` al terminar y despierta a quien la espera (`CLONE_CHILD_CLEARTID`): así se
//! espera un hilo con un `futex`, sin nada más.
//!
//! La función del hilo no puede usar cosas de `std` que necesiten el TLS del hilo (no se
//! le arma uno): solo memoria compartida, atómicos y llamadas al kernel.

use crate::{nr, syscall6, Res};
use core::sync::atomic::{AtomicU32, Ordering};

const CLONE_VM: usize = 0x100;
const CLONE_FS: usize = 0x200;
const CLONE_FILES: usize = 0x400;
const CLONE_SIGHAND: usize = 0x800;
const CLONE_THREAD: usize = 0x10000;
const CLONE_SYSVSEM: usize = 0x40000;
const CLONE_PARENT_SETTID: usize = 0x100000;
const CLONE_CHILD_CLEARTID: usize = 0x200000;
const BANDERAS: usize = CLONE_VM | CLONE_FS | CLONE_FILES | CLONE_SIGHAND | CLONE_THREAD | CLONE_SYSVSEM | CLONE_PARENT_SETTID | CLONE_CHILD_CLEARTID;

/// FUTEX_WAIT sin la marca de privado.
const FUTEX_WAIT: usize = 0;

/// Pila más chica que se acepta (bytes).
pub const PILA_MINIMA: usize = 16 * 1024;

/// Un hilo: su número mientras vive, 0 cuando terminó. Tiene que vivir más que el hilo
/// (lo escribe el kernel al terminar): un `static` o memoria de `main`.
pub struct Hilo {
    vivo: AtomicU32,
}

impl Hilo {
    pub const fn nuevo() -> Self {
        Self { vivo: AtomicU32::new(0) }
    }

    /// Número del hilo (tid) mientras vive; 0 si terminó o no arrancó.
    pub fn tid(&self) -> u32 {
        self.vivo.load(Ordering::Acquire)
    }

    /// Espera a que termine.
    pub fn esperar(&self) {
        loop {
            let t = self.vivo.load(Ordering::Acquire);
            if t == 0 {
                return;
            }
            // El kernel avisa el fin con un FUTEX_WAKE compartido (sin PRIVATE): la espera
            // tiene que ser compartida también, si no, no lo oye.
            unsafe { syscall6(nr::FUTEX, self.vivo.as_ptr() as usize, FUTEX_WAIT, t as usize, 0, 0, 0) };
        }
    }
}

/// Lanza `f(arg)` en un hilo nuevo, con la pila `pila`. `hilo` tiene que estar libre (no
/// vivo). Devuelve el tid.
///
/// # Seguridad
/// `pila` y `hilo` tienen que seguir valiendo hasta que el hilo termine (por eso `'static`),
/// y `f` no puede usar el TLS de `std`.
pub unsafe fn lanzar(pila: &'static mut [u8], hilo: &'static Hilo, f: fn(usize), arg: usize) -> Res<u32> {
    if pila.len() < PILA_MINIMA {
        return Err(crate::Errno(22)); // EINVAL
    }
    // La punta de la pila, alineada a 16, con la función y su argumento arriba de todo.
    let tope = (pila.as_mut_ptr() as usize + pila.len()) & !15;
    let sp = tope - 16;
    unsafe {
        *(sp as *mut usize) = f as usize;
        *((sp + 8) as *mut usize) = arg;
    }
    let vivo = hilo.vivo.as_ptr() as usize;
    let r = unsafe { clonar(sp, vivo) };
    if r < 0 {
        return Err(crate::Errno((-r) as i32));
    }
    Ok(r as u32)
}

#[cfg(target_arch = "x86_64")]
unsafe fn clonar(sp: usize, vivo: usize) -> isize {
    let r: isize;
    unsafe {
        core::arch::asm!(
            "syscall",
            "test rax, rax",
            "jnz 2f",
            // El hilo nuevo: rsp = sp, con [f, arg] arriba.
            "pop rax",
            "pop rdi",
            "call rax",
            // Terminar solo este hilo.
            "mov eax, 60",
            "xor edi, edi",
            "syscall",
            "ud2",
            "2:",
            inlateout("rax") 56isize => r,
            in("rdi") BANDERAS,
            in("rsi") sp,
            in("rdx") vivo,
            in("r10") vivo,
            in("r8") 0usize,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    r
}

/// aarch64: clone(banderas, pila, ptid, tls, ctid) = 220; exit = 93. Escrito con la misma
/// forma que el de x86_64; sin probar en una máquina aarch64 todavía.
#[cfg(target_arch = "aarch64")]
unsafe fn clonar(sp: usize, vivo: usize) -> isize {
    let r: isize;
    unsafe {
        core::arch::asm!(
            "svc 0",
            "cbnz x0, 2f",
            "ldr x9, [sp]",
            "ldr x0, [sp, #8]",
            "add sp, sp, #16",
            "blr x9",
            "mov x8, #93",
            "mov x0, #0",
            "svc 0",
            "brk #0",
            "2:",
            inlateout("x0") BANDERAS as isize => r,
            in("x1") sp,
            in("x2") vivo,
            in("x3") 0usize,
            in("x4") vivo,
            in("x8") 220usize,
            lateout("x9") _,
            lateout("x30") _,
            options(nostack),
        );
    }
    r
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use core::sync::atomic::AtomicU64;

    static CUENTA: AtomicU64 = AtomicU64::new(0);
    static EN_CPU: AtomicU32 = AtomicU32::new(u32::MAX);
    static H1: Hilo = Hilo::nuevo();
    static H2: Hilo = Hilo::nuevo();

    fn sumar(n: usize) {
        for _ in 0..n {
            CUENTA.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn fijado(cpu: usize) {
        if crate::nucleos::fijar_en(cpu as u16).is_ok() {
            if let Ok(c) = crate::nucleos::cpu_actual() {
                EN_CPU.store(c as u32, Ordering::Release);
            }
        }
    }

    fn pila() -> &'static mut [u8] {
        let n = 64 * 1024;
        let p = crate::mmap_anon(n).unwrap();
        unsafe { core::slice::from_raw_parts_mut(p, n) }
    }

    #[test]
    fn dos_hilos_suman_en_la_misma_memoria_y_se_esperan() {
        unsafe {
            assert!(lanzar(pila(), &H1, sumar, 100_000).unwrap() > 0);
            assert!(lanzar(pila(), &H2, sumar, 50_000).unwrap() > 0);
        }
        H1.esperar();
        H2.esperar();
        assert_eq!((H1.tid(), H2.tid()), (0, 0), "terminaron");
        assert_eq!(CUENTA.load(Ordering::Relaxed), 150_000);
    }

    #[test]
    fn un_hilo_fijado_corre_en_su_cpu() {
        static H: Hilo = Hilo::nuevo();
        let ultima = crate::nucleos::Topologia::leer().cpus().last().map_or(0, |c| c.cpu as usize);
        unsafe {
            lanzar(pila(), &H, fijado, ultima).unwrap();
        }
        H.esperar();
        assert_eq!(EN_CPU.load(Ordering::Acquire), ultima as u32);
    }

    #[test]
    fn una_pila_muy_chica_no_arranca() {
        static H: Hilo = Hilo::nuevo();
        let p = std::boxed::Box::leak(std::boxed::Box::new([0u8; 1024]));
        assert!(matches!(unsafe { lanzar(p, &H, sumar, 1) }, Err(crate::Errno(22))));
        assert_eq!(H.tid(), 0);
    }
}
