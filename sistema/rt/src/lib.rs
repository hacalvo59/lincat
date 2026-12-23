#![no_std]

pub use kernel as kernel;

#[macro_export]
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        use ::core::fmt::Write as _;
        let _ = ::core::writeln!($crate::kernel::Stderr, $($arg)*);
    }};
}

/// Punto de entrada: `entry!(mi_funcion)` con `fn mi_funcion() -> i32`.
/// El binario necesita `#![no_std]` y `#![no_main]`.
///
/// También pone el manejo de los pánicos del programa. Va acá, en el programa, y no en `rt`:
/// así una biblioteca que usa `rt` se puede probar con la biblioteca estándar, que trae el suyo.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[panic_handler]
        fn __rg_panico(info: &::core::panic::PanicInfo) -> ! {
            $crate::panico(info)
        }
        #[no_mangle]
        pub extern "C" fn __rg_main(pila: *const usize) -> ! {
            $crate::fijar_pila_inicial(pila);
            let code: i32 = $main();
            $crate::kernel::exit(code)
        }
        #[cfg(target_arch = "x86_64")]
        ::core::arch::global_asm!(
            ".globl _start",
            "_start:",
            "xor ebp, ebp",
            "mov rdi, rsp",
            "and rsp, -16",
            "call __rg_main",
            "ud2",
        );
        #[cfg(target_arch = "aarch64")]
        ::core::arch::global_asm!(
            ".globl _start",
            "_start:",
            "mov x29, xzr",
            "mov x0, sp",
            "and sp, x0, #-16",
            "bl __rg_main",
            "brk #0",
        );
    };
}

// ── Argumentos y entorno ────────────────────────────────────────────────
// Al arrancar, la pila tiene: argc, argv[0..argc], NULL, envp[..], NULL.

static PILA_INICIAL: core::sync::atomic::AtomicPtr<usize> = core::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

#[doc(hidden)]
pub fn fijar_pila_inicial(pila: *const usize) {
    PILA_INICIAL.store(pila as *mut usize, core::sync::atomic::Ordering::Relaxed);
}

/// Bytes de una cadena C terminada en 0 (sin el 0).
unsafe fn cadena_c(p: *const u8) -> &'static [u8] {
    core::slice::from_raw_parts(p, strlen(p))
}

/// Argumentos del programa (el primero es el nombre del ejecutable).
pub fn argumentos() -> impl Iterator<Item = &'static [u8]> {
    let pila = PILA_INICIAL.load(core::sync::atomic::Ordering::Relaxed) as *const usize;
    // SAFETY: el kernel deja argc y argv en la pila inicial, válidos todo el programa.
    let argc = if pila.is_null() { 0 } else { unsafe { *pila } };
    (0..argc).map(move |i| unsafe { cadena_c(*pila.add(1 + i) as *const u8) })
}

/// El entorno tal como lo dejó el kernel (lista de cadenas terminada en un puntero nulo), para
/// pasárselo a un programa que se lanza. Nulo si no se conoce.
pub fn entorno_crudo() -> *const *const u8 {
    let pila = PILA_INICIAL.load(core::sync::atomic::Ordering::Relaxed) as *const usize;
    if pila.is_null() {
        return core::ptr::null();
    }
    // SAFETY: envp empieza después de argc, argv y su NULL.
    unsafe { pila.add(1 + *pila + 1) as *const *const u8 }
}

/// Valor de una variable de entorno ("HOME" → "/home/usuario").
pub fn entorno(nombre: &[u8]) -> Option<&'static [u8]> {
    let pila = PILA_INICIAL.load(core::sync::atomic::Ordering::Relaxed) as *const usize;
    if pila.is_null() {
        return None;
    }
    // SAFETY: envp empieza después de argv y su NULL; termina en otro NULL.
    unsafe {
        let argc = *pila;
        let mut p = pila.add(1 + argc + 1);
        while *p != 0 {
            let v = cadena_c(*p as *const u8);
            if v.len() > nombre.len() && v.starts_with(nombre) && v[nombre.len()] == b'=' {
                return Some(&v[nombre.len() + 1..]);
            }
            p = p.add(1);
        }
    }
    None
}

/// Lo que hace un programa cuando entra en pánico: dice por qué y termina con el código 101.
/// Lo llama el manejo de pánicos que pone [`entry!`].
#[doc(hidden)]
pub fn panico(info: &core::panic::PanicInfo) -> ! {
    use core::fmt::Write;
    let _ = writeln!(kernel::Stderr, "panic: {}", info);
    kernel::exit(101)
}

// ── strlen ──────────────────────────────────────────────────────────────
// LLVM reconoce los bucles "contar hasta el 0" y los cambia por `strlen`, que
// sin libc no existe. Lecturas volátiles: no lo puede volver a convertir.

/// # Safety
/// `s` debe apuntar a una cadena terminada en 0.
#[no_mangle]
pub unsafe extern "C" fn strlen(s: *const u8) -> usize {
    let mut n = 0;
    while core::ptr::read_volatile(s.add(n)) != 0 {
        n += 1;
    }
    n
}

// ── Funciones de memoria ────────────────────────────────────────────────
// x86_64: `rep movsb/stosb` (rápido con ERMS/FSRM). Otras: bucles volátiles, que LLVM
// no puede convertir de nuevo en una llamada a memcpy (recursión infinita).

#[cfg(target_arch = "x86_64")]
#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    core::arch::asm!("rep movsb", inout("rcx") n => _, inout("rdi") dst => _, inout("rsi") src => _,
        options(nostack, preserves_flags));
    dst
}

#[cfg(target_arch = "x86_64")]
#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut u8, c: i32, n: usize) -> *mut u8 {
    core::arch::asm!("rep stosb", inout("rcx") n => _, inout("rdi") dst => _, in("al") c as u8,
        options(nostack, preserves_flags));
    dst
}

#[cfg(not(target_arch = "x86_64"))]
#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    let mut i = 0;
    while i < n {
        core::ptr::write_volatile(dst.add(i), core::ptr::read_volatile(src.add(i)));
        i += 1;
    }
    dst
}

#[cfg(not(target_arch = "x86_64"))]
#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut u8, c: i32, n: usize) -> *mut u8 {
    let mut i = 0;
    while i < n {
        core::ptr::write_volatile(dst.add(i), c as u8);
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memmove(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    if (dst as usize) <= (src as usize) || (dst as usize) >= (src as usize).wrapping_add(n) {
        memcpy(dst, src, n)
    } else {
        let mut i = n;
        while i > 0 {
            i -= 1;
            core::ptr::write_volatile(dst.add(i), core::ptr::read_volatile(src.add(i)));
        }
        dst
    }
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    let mut i = 0;
    while i < n {
        let (x, y) = (
            core::ptr::read_volatile(a.add(i)),
            core::ptr::read_volatile(b.add(i)),
        );
        if x != y {
            return x as i32 - y as i32;
        }
        i += 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn bcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    memcmp(a, b, n)
}
