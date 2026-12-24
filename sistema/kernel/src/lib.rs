//! kernel: único crate con `asm!`. Syscalls directos de Linux, sin libc.
#![no_std]

use core::arch::asm;
use core::sync::atomic::AtomicU32;

// ── Instrucción de syscall por arquitectura ─────────────────────────────

#[cfg(target_arch = "x86_64")]
#[inline(always)]
pub unsafe fn syscall6(
    n: usize,
    a1: usize,
    a2: usize,
    a3: usize,
    a4: usize,
    a5: usize,
    a6: usize,
) -> isize {
    let ret: usize;
    asm!("syscall",
        inlateout("rax") n => ret,
        in("rdi") a1, in("rsi") a2, in("rdx") a3,
        in("r10") a4, in("r8") a5, in("r9") a6,
        lateout("rcx") _, lateout("r11") _,
        options(nostack));
    ret as isize
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
pub unsafe fn syscall6(
    n: usize,
    a1: usize,
    a2: usize,
    a3: usize,
    a4: usize,
    a5: usize,
    a6: usize,
) -> isize {
    let ret: usize;
    asm!("svc 0",
        in("x8") n,
        inlateout("x0") a1 => ret,
        in("x1") a2, in("x2") a3, in("x3") a4, in("x4") a5, in("x5") a6,
        options(nostack));
    ret as isize
}

// ── Números de syscall ──────────────────────────────────────────────────

#[cfg(target_arch = "x86_64")]
pub mod nr {
    pub const READ: usize = 0;
    pub const WRITE: usize = 1;
    pub const CLOSE: usize = 3;
    pub const MMAP: usize = 9;
    pub const MUNMAP: usize = 11;
    pub const IOCTL: usize = 16;
    pub const NANOSLEEP: usize = 35;
    pub const FUTEX: usize = 202;
    pub const CLOCK_GETTIME: usize = 228;
    pub const CLOCK_NANOSLEEP: usize = 230;
    pub const EXIT_GROUP: usize = 231;
    pub const EPOLL_CREATE1: usize = 291;
    pub const EPOLL_CTL: usize = 233;
    pub const EPOLL_WAIT: usize = 232;
    pub const PIPE2: usize = 293;
    pub const OPENAT: usize = 257;
    pub const LSEEK: usize = 8;
    pub const FSYNC: usize = 74;
    pub const FTRUNCATE: usize = 77;
    pub const GETDENTS64: usize = 217;
    pub const MKDIRAT: usize = 258;
    pub const UNLINKAT: usize = 263;
    pub const RENAMEAT2: usize = 316;
    pub const FCHOWNAT: usize = 260;
    pub const STATX: usize = 332;
    pub const SOCKET: usize = 41;
    pub const CONNECT: usize = 42;
    pub const SHUTDOWN: usize = 48;
    pub const SETSOCKOPT: usize = 54;
    pub const SCHED_SETAFFINITY: usize = 203;
    pub const SCHED_GETAFFINITY: usize = 204;
    pub const GETCPU: usize = 309;
    pub const SCHED_SETSCHEDULER: usize = 144;
    pub const MLOCKALL: usize = 151;
    pub const SENDMSG: usize = 46;
    pub const RECVMSG: usize = 47;
    pub const MEMFD_CREATE: usize = 319;
    pub const GETUID: usize = 102;
}

#[cfg(target_arch = "aarch64")]
pub mod nr {
    pub const IOCTL: usize = 29;
    pub const OPENAT: usize = 56;
    pub const CLOSE: usize = 57;
    pub const READ: usize = 63;
    pub const WRITE: usize = 64;
    pub const EXIT_GROUP: usize = 94;
    pub const FUTEX: usize = 98;
    pub const NANOSLEEP: usize = 101;
    pub const CLOCK_GETTIME: usize = 113;
    pub const CLOCK_NANOSLEEP: usize = 115;
    pub const MUNMAP: usize = 215;
    pub const MMAP: usize = 222;
    pub const EPOLL_CREATE1: usize = 20;
    pub const EPOLL_CTL: usize = 21;
    pub const EPOLL_WAIT: usize = 22;
    pub const PIPE2: usize = 59;
    pub const LSEEK: usize = 62;
    pub const FSYNC: usize = 82;
    pub const FTRUNCATE: usize = 46;
    pub const GETDENTS64: usize = 61;
    pub const MKDIRAT: usize = 34;
    pub const UNLINKAT: usize = 35;
    pub const RENAMEAT2: usize = 276;
    pub const FCHOWNAT: usize = 54;
    pub const STATX: usize = 291;
    pub const SOCKET: usize = 198;
    pub const CONNECT: usize = 203;
    pub const SHUTDOWN: usize = 210;
    pub const SETSOCKOPT: usize = 208;
    pub const SCHED_SETAFFINITY: usize = 122;
    pub const SCHED_GETAFFINITY: usize = 123;
    pub const GETCPU: usize = 168;
    pub const SCHED_SETSCHEDULER: usize = 119;
    pub const MLOCKALL: usize = 230;
    pub const SENDMSG: usize = 211;
    pub const RECVMSG: usize = 212;
    pub const MEMFD_CREATE: usize = 279;
    pub const GETUID: usize = 174;
}

pub mod nucleos;
/// Hilos sin libc (los trabajadores del planificador del bus).
pub mod hilo;
pub mod proceso;
/// Avisos de archivos y carpetas que cambian (inotify).
pub mod vigilar;
/// El reloj invariante del procesador (el tiempo T del bus).
pub mod reloj;

// ── Errores ─────────────────────────────────────────────────────────────

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Errno(pub i32);
pub type Res<T> = Result<T, Errno>;

pub const EINTR: i32 = 4;
pub const EAGAIN: i32 = 11;
pub const EPERM: i32 = 1;
pub const EBUSY: i32 = 16;
pub const ENOENT: i32 = 2;
pub const EEXIST: i32 = 17;
pub const ENAMETOOLONG: i32 = 36;
pub const ETIMEDOUT: i32 = 110;
pub const ECONNREFUSED: i32 = 111;

#[inline(always)]
fn check(r: isize) -> Res<usize> {
    if (-4095..0).contains(&r) {
        Err(Errno((-r) as i32))
    } else {
        Ok(r as usize)
    }
}

// ── Archivos ────────────────────────────────────────────────────────────

pub const O_RDONLY: u32 = 0;
pub const O_RDWR: u32 = 2;
pub const O_NONBLOCK: u32 = 0o4000;
pub const O_CLOEXEC: u32 = 0o2000000;
pub const O_WRONLY: u32 = 1;
pub const O_CREAT: u32 = 0o100;
pub const O_EXCL: u32 = 0o200;
pub const O_TRUNC: u32 = 0o1000;
pub const O_APPEND: u32 = 0o2000;
/// Difiere entre arquitecturas (x86_64 vs aarch64).
#[cfg(target_arch = "x86_64")]
pub const O_DIRECTORY: u32 = 0o200000;
#[cfg(target_arch = "aarch64")]
pub const O_DIRECTORY: u32 = 0o40000;
const AT_FDCWD: isize = -100;

/// `path` DEBE terminar en 0 (por ejemplo `b"/dev/dri/card0\0"`).
pub fn open(path: &[u8], flags: u32) -> Res<i32> {
    debug_assert!(path.last() == Some(&0));
    check(unsafe {
        syscall6(
            nr::OPENAT,
            AT_FDCWD as usize,
            path.as_ptr() as usize,
            flags as usize,
            0,
            0,
            0,
        )
    })
    .map(|v| v as i32)
}

pub fn close(fd: i32) -> Res<()> {
    check(unsafe { syscall6(nr::CLOSE, fd as usize, 0, 0, 0, 0, 0) }).map(|_| ())
}

pub fn read(fd: i32, buf: &mut [u8]) -> Res<usize> {
    check(unsafe {
        syscall6(
            nr::READ,
            fd as usize,
            buf.as_mut_ptr() as usize,
            buf.len(),
            0,
            0,
            0,
        )
    })
}

pub fn write(fd: i32, buf: &[u8]) -> Res<usize> {
    check(unsafe {
        syscall6(
            nr::WRITE,
            fd as usize,
            buf.as_ptr() as usize,
            buf.len(),
            0,
            0,
            0,
        )
    })
}

pub fn ioctl(fd: i32, req: usize, arg: usize) -> Res<usize> {
    check(unsafe { syscall6(nr::IOCTL, fd as usize, req, arg, 0, 0, 0) })
}

// ── Memoria ─────────────────────────────────────────────────────────────

pub const PROT_READ: usize = 1;
pub const PROT_WRITE: usize = 2;
pub const MAP_SHARED: usize = 1;
pub const MAP_PRIVATE: usize = 2;
pub const MAP_ANONYMOUS: usize = 0x20;

pub unsafe fn mmap(len: usize, prot: usize, flags: usize, fd: i32, off: usize) -> Res<*mut u8> {
    check(syscall6(nr::MMAP, 0, len, prot, flags, fd as usize, off)).map(|p| p as *mut u8)
}

/// Memoria anónima de lectura/escritura (arena inicial).
pub fn mmap_anon(len: usize) -> Res<*mut u8> {
    unsafe {
        mmap(
            len,
            PROT_READ | PROT_WRITE,
            MAP_PRIVATE | MAP_ANONYMOUS,
            -1,
            0,
        )
    }
}

/// Mapea un fd (dumb buffer de DRM, /dev/fb0...).
pub fn mmap_fd(fd: i32, len: usize, off: usize) -> Res<*mut u8> {
    unsafe { mmap(len, PROT_READ | PROT_WRITE, MAP_SHARED, fd, off) }
}

pub unsafe fn munmap(p: *mut u8, len: usize) -> Res<()> {
    check(syscall6(nr::MUNMAP, p as usize, len, 0, 0, 0, 0)).map(|_| ())
}

// ── Tiempo ──────────────────────────────────────────────────────────────

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Timespec {
    pub sec: i64,
    pub nsec: i64,
}

/// La hora del reloj civil: segundos desde 1970 (UTC).
pub fn ahora_unix() -> i64 {
    let mut ts = Timespec::default();
    // SAFETY: CLOCK_REALTIME (0) escribe un Timespec propio.
    unsafe { syscall6(nr::CLOCK_GETTIME, 0, &mut ts as *mut _ as usize, 0, 0, 0, 0) };
    ts.sec
}

pub fn monotonic() -> Timespec {
    let mut ts = Timespec::default();
    unsafe { syscall6(nr::CLOCK_GETTIME, 1, &mut ts as *mut _ as usize, 0, 0, 0, 0) };
    ts
}

pub fn monotonic_ns() -> u64 {
    let t = monotonic();
    t.sec as u64 * 1_000_000_000 + t.nsec as u64
}

/// **Duerme hasta el instante `ns`** del reloj monótono (en ns, el mismo de [`monotonic_ns`]): la
/// espera absoluta del ciclo, que no acumula atraso de un ciclo al siguiente. Si la interrumpe
/// una señal, vuelve a dormir hasta el mismo instante.
pub fn dormir_hasta_ns(ns: u64) {
    const CLOCK_MONOTONIC: usize = 1;
    const TIMER_ABSTIME: usize = 1;
    let ts = Timespec { sec: (ns / 1_000_000_000) as i64, nsec: (ns % 1_000_000_000) as i64 };
    loop {
        let r = unsafe { syscall6(nr::CLOCK_NANOSLEEP, CLOCK_MONOTONIC, TIMER_ABSTIME, &ts as *const _ as usize, 0, 0, 0) };
        // clock_nanosleep devuelve el error en positivo o negativo según la vía: 4 = EINTR.
        if r != -4 && r != 4 {
            return;
        }
    }
}

/// Duerme `ns` nanosegundos; se reanuda si una señal lo interrumpe (EINTR).
pub fn sleep_ns(ns: u64) {
    let mut req = Timespec {
        sec: (ns / 1_000_000_000) as i64,
        nsec: (ns % 1_000_000_000) as i64,
    };
    let mut rem = Timespec::default();
    loop {
        let r = unsafe {
            syscall6(
                nr::NANOSLEEP,
                &req as *const _ as usize,
                &mut rem as *mut _ as usize,
                0,
                0,
                0,
                0,
            )
        };
        if r == -(EINTR as isize) {
            req = rem;
        } else {
            return;
        }
    }
}

// ── epoll: dormir hasta que haya entrada ────────────────────────────────

/// fd listo para lectura.
pub const EPOLLIN: u32 = 0x001;
/// Cerrar el epoll si el proceso hace exec (epoll_create1).
pub const EPOLL_CLOEXEC: u32 = 0o2_000_000;

/// `struct epoll_event` de Linux: `{ u32 events; u64 data }` con relleno a 8.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct EpollEvento {
    pub eventos: u32,
    pad: u32,
    pub dato: u64,
}

impl EpollEvento {
    pub const fn nuevo() -> Self {
        Self { eventos: 0, pad: 0, dato: 0 }
    }
}

/// Crea una instancia epoll (`epoll_create1(EPOLL_CLOEXEC)`).
pub fn epoll_crear() -> Res<i32> {
    check(unsafe { syscall6(nr::EPOLL_CREATE1, EPOLL_CLOEXEC as usize, 0, 0, 0, 0, 0) })
        .map(|r| r as i32)
}

/// Registra `fd` en `ep` con EPOLLIN (nivel) y `dato` de ida y vuelta.
pub fn epoll_agregar(ep: i32, fd: i32, dato: u64) -> Res<()> {
    let mut ev = EpollEvento::nuevo();
    ev.eventos = EPOLLIN;
    ev.dato = dato;
    check(unsafe {
        syscall6(
            nr::EPOLL_CTL,
            ep as usize,
            1, // EPOLL_CTL_ADD
            fd as usize,
            &mut ev as *mut EpollEvento as usize,
            0,
            0,
        )
    })
    .map(|_| ())
}

/// Espera hasta `timeout_ms` (−1 = infinito, 0 = sondeo) y llena `evs`.
/// Devuelve cuántos fd quedaron listos. Un despertar por señal (EINTR)
/// reporta 0: el que espera repite.
pub fn epoll_esperar(ep: i32, evs: &mut [EpollEvento], timeout_ms: i32) -> Res<usize> {
    if evs.is_empty() {
        return Ok(0);
    }
    check(unsafe {
        syscall6(
            nr::EPOLL_WAIT,
            ep as usize,
            evs.as_mut_ptr() as usize,
            evs.len(),
            timeout_ms as usize,
            0,
            0,
        )
    })
    .map(|n| n as usize)
}

/// Crea un pipe: `fds[0]` lectura, `fds[1]` escritura (`pipe2`, flags p.ej. 0).
pub fn pipe2(fds: &mut [i32; 2], flags: u32) -> Res<()> {
    check(unsafe { syscall6(nr::PIPE2, fds.as_mut_ptr() as usize, flags as usize, 0, 0, 0, 0) })
        .map(|_| ())
}

// ── Archivos y carpetas ─────────────────────────────────────────────────
//
// Las rutas son bytes terminados en 0 (como `open`). Para armar rutas sin alloc
// está `Ruta` (buffer fijo de `RUTA_MAX` bytes).

/// Largo máximo de una ruta (PATH_MAX de Linux).
pub const RUTA_MAX: usize = 4096;

/// Ruta armada en un buffer fijo, siempre terminada en 0.
#[derive(Clone)]
pub struct Ruta {
    bytes: [u8; RUTA_MAX],
    largo: usize,
}

impl Ruta {
    pub const fn vacia() -> Self {
        Self { bytes: [0; RUTA_MAX], largo: 0 }
    }

    /// Ruta desde bytes (con o sin el 0 final). Error si no entra o tiene un 0 adentro.
    pub fn de(texto: &[u8]) -> Res<Self> {
        let mut r = Self::vacia();
        r.agregar(texto)?;
        Ok(r)
    }

    /// Agrega bytes al final (ignora un 0 final).
    pub fn agregar(&mut self, texto: &[u8]) -> Res<()> {
        let texto = match texto.last() {
            Some(0) => &texto[..texto.len() - 1],
            _ => texto,
        };
        if texto.contains(&0) || self.largo + texto.len() >= RUTA_MAX {
            return Err(Errno(ENAMETOOLONG));
        }
        self.bytes[self.largo..self.largo + texto.len()].copy_from_slice(texto);
        self.largo += texto.len();
        self.bytes[self.largo] = 0;
        Ok(())
    }

    /// Agrega un componente con '/' en medio si hace falta.
    pub fn unir(&mut self, nombre: &[u8]) -> Res<()> {
        if self.largo > 0 && self.bytes[self.largo - 1] != b'/' {
            self.agregar(b"/")?;
        }
        self.agregar(nombre)
    }

    /// Bytes con el 0 final (para pasar a las syscalls).
    pub fn con_cero(&self) -> &[u8] {
        &self.bytes[..self.largo + 1]
    }

    /// Bytes sin el 0 final.
    pub fn como_bytes(&self) -> &[u8] {
        &self.bytes[..self.largo]
    }
}

/// `openat` con permisos para `O_CREAT` (p. ej. 0o644).
pub fn open_modo(path: &[u8], flags: u32, modo: u32) -> Res<i32> {
    if path.last() != Some(&0) {
        return Err(Errno(ENAMETOOLONG));
    }
    check(unsafe { syscall6(nr::OPENAT, AT_FDCWD as usize, path.as_ptr() as usize, flags as usize, modo as usize, 0, 0) })
        .map(|v| v as i32)
}

/// Crea (o vacía) un archivo para escribir.
pub fn crear(path: &[u8], modo: u32) -> Res<i32> {
    open_modo(path, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, modo)
}

/// Escribe todo `buf` (reintenta escrituras parciales y EINTR).
pub fn escribir_todo(fd: i32, mut buf: &[u8]) -> Res<()> {
    while !buf.is_empty() {
        match write(fd, buf) {
            Ok(0) => return Err(Errno(5)), // EIO: el destino no acepta más
            Ok(n) => buf = &buf[n..],
            Err(Errno(EINTR)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Lee hasta llenar `buf` o llegar al final. Devuelve cuántos bytes leyó.
pub fn leer_hasta(fd: i32, buf: &mut [u8]) -> Res<usize> {
    let mut total = 0;
    while total < buf.len() {
        match read(fd, &mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(Errno(EINTR)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(total)
}

/// Fuerza los datos del archivo al disco.
pub fn fsync(fd: i32) -> Res<()> {
    check(unsafe { syscall6(nr::FSYNC, fd as usize, 0, 0, 0, 0, 0) }).map(|_| ())
}

/// Corta (o alarga con ceros) el archivo a `largo` bytes.
pub fn ftruncate(fd: i32, largo: u64) -> Res<()> {
    check(unsafe { syscall6(nr::FTRUNCATE, fd as usize, largo as usize, 0, 0, 0, 0) }).map(|_| ())
}

/// Posición de lectura/escritura: `desde` 0 = inicio, 1 = actual, 2 = final.
pub fn lseek(fd: i32, desplazamiento: i64, desde: u32) -> Res<u64> {
    check(unsafe { syscall6(nr::LSEEK, fd as usize, desplazamiento as usize, desde as usize, 0, 0, 0) }).map(|v| v as u64)
}

/// Cambia el dueño de `ruta` (terminada en 0) al usuario `uid` y el grupo `gid` (hace falta
/// ser root, salvo para cambiar solo el grupo a uno propio).
pub fn cambiar_dueno(ruta: &[u8], uid: u32, gid: u32) -> Res<()> {
    if ruta.last() != Some(&0) {
        return Err(Errno(ENAMETOOLONG));
    }
    check(unsafe { syscall6(nr::FCHOWNAT, AT_FDCWD as usize, ruta.as_ptr() as usize, uid as usize, gid as usize, 0, 0) }).map(|_| ())
}

/// Renombra (reemplaza el destino si existe: atómico en el mismo disco).
pub fn renombrar(viejo: &[u8], nuevo: &[u8]) -> Res<()> {
    if viejo.last() != Some(&0) || nuevo.last() != Some(&0) {
        return Err(Errno(ENAMETOOLONG));
    }
    check(unsafe {
        syscall6(nr::RENAMEAT2, AT_FDCWD as usize, viejo.as_ptr() as usize, AT_FDCWD as usize, nuevo.as_ptr() as usize, 0, 0)
    })
    .map(|_| ())
}

/// Borra un archivo.
pub fn borrar(path: &[u8]) -> Res<()> {
    if path.last() != Some(&0) {
        return Err(Errno(ENAMETOOLONG));
    }
    check(unsafe { syscall6(nr::UNLINKAT, AT_FDCWD as usize, path.as_ptr() as usize, 0, 0, 0, 0) }).map(|_| ())
}

/// Borra una carpeta vacía.
pub fn borrar_carpeta(path: &[u8]) -> Res<()> {
    if path.last() != Some(&0) {
        return Err(Errno(ENAMETOOLONG));
    }
    const AT_REMOVEDIR: usize = 0x200;
    check(unsafe { syscall6(nr::UNLINKAT, AT_FDCWD as usize, path.as_ptr() as usize, AT_REMOVEDIR, 0, 0, 0) }).map(|_| ())
}

/// Crea una carpeta.
pub fn crear_carpeta(path: &[u8], modo: u32) -> Res<()> {
    if path.last() != Some(&0) {
        return Err(Errno(ENAMETOOLONG));
    }
    check(unsafe { syscall6(nr::MKDIRAT, AT_FDCWD as usize, path.as_ptr() as usize, modo as usize, 0, 0, 0) }).map(|_| ())
}

/// Tipo de una entrada de carpeta o archivo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoEntrada {
    Archivo,
    Carpeta,
    Enlace,
    Otro,
}

/// Datos de un archivo (de `statx`, mismo formato en x86_64 y aarch64).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Estado {
    pub tamano: u64,
    pub tipo: TipoEntrada,
    /// Última modificación, segundos desde 1970.
    pub modificado: i64,
    /// Los permisos (los 12 bits de abajo del modo: 0o755, 0o644…).
    pub permisos: u32,
}

const fn tipo_de_modo(modo: u32) -> TipoEntrada {
    match modo & 0o170000 {
        0o100000 => TipoEntrada::Archivo,
        0o040000 => TipoEntrada::Carpeta,
        0o120000 => TipoEntrada::Enlace,
        _ => TipoEntrada::Otro,
    }
}

fn statx_crudo(dirfd: isize, path: &[u8], flags: usize) -> Res<Estado> {
    // struct statx: 256 bytes. modo en 28 (u16), tamaño en 40, mtime.tv_sec en 112.
    let mut b = [0u64; 32];
    const STATX_BASIC_STATS: usize = 0x7ff;
    check(unsafe {
        syscall6(nr::STATX, dirfd as usize, path.as_ptr() as usize, flags, STATX_BASIC_STATS, b.as_mut_ptr() as usize, 0)
    })?;
    // SAFETY: lectura de un buffer propio alineado a 8.
    let bytes: &[u8; 256] = unsafe { &*(b.as_ptr() as *const [u8; 256]) };
    let modo = u16::from_ne_bytes([bytes[28], bytes[29]]) as u32;
    Ok(Estado {
        tamano: b[5],
        tipo: tipo_de_modo(modo),
        modificado: b[14] as i64,
        permisos: modo & 0o7777,
    })
}

/// Estado de una ruta (sigue enlaces).
pub fn estado(path: &[u8]) -> Res<Estado> {
    if path.last() != Some(&0) {
        return Err(Errno(ENAMETOOLONG));
    }
    statx_crudo(AT_FDCWD, path, 0)
}

/// Estado de un fd abierto.
pub fn estado_fd(fd: i32) -> Res<Estado> {
    const AT_EMPTY_PATH: usize = 0x1000;
    statx_crudo(fd as isize, b"\0", AT_EMPTY_PATH)
}

/// Lista una carpeta llamando a `f(nombre, tipo)` por cada entrada (sin "." ni
/// ".."). Sin alloc: lee en bloques de 4 KiB.
pub fn listar_carpeta(path: &[u8], mut f: impl FnMut(&[u8], TipoEntrada)) -> Res<()> {
    let fd = open_modo(path, O_RDONLY | O_DIRECTORY | O_CLOEXEC, 0)?;
    let mut b = [0u64; 512]; // 4 KiB alineados a 8 (dirent64 lo requiere)
    let resultado = loop {
        let n = match check(unsafe { syscall6(nr::GETDENTS64, fd as usize, b.as_mut_ptr() as usize, 4096, 0, 0, 0) }) {
            Ok(0) => break Ok(()),
            Ok(n) => n,
            Err(Errno(EINTR)) => continue,
            Err(e) => break Err(e),
        };
        // SAFETY: el kernel llenó `n` bytes del buffer propio.
        let bytes: &[u8] = unsafe { core::slice::from_raw_parts(b.as_ptr() as *const u8, n) };
        let mut off = 0;
        while off + 19 <= n {
            // struct linux_dirent64 { u64 ino; i64 off; u16 reclen; u8 type; char name[]; }
            let reclen = u16::from_ne_bytes([bytes[off + 16], bytes[off + 17]]) as usize;
            if reclen == 0 || off + reclen > n {
                break;
            }
            let tipo = match bytes[off + 18] {
                8 => TipoEntrada::Archivo,
                4 => TipoEntrada::Carpeta,
                10 => TipoEntrada::Enlace,
                _ => TipoEntrada::Otro,
            };
            let nombre = &bytes[off + 19..off + reclen];
            let largo = nombre.iter().position(|&c| c == 0).unwrap_or(nombre.len());
            let nombre = &nombre[..largo];
            if nombre != b"." && nombre != b".." {
                f(nombre, tipo);
            }
            off += reclen;
        }
    };
    let _ = close(fd);
    resultado
}

/// Guarda `datos` en `path` sin riesgo de perder el archivo anterior: escribe
/// en "<path>.guardando~", fuerza al disco y renombra encima (atómico).
pub fn guardar_seguro(path: &[u8], datos: &[u8], modo: u32) -> Res<()> {
    let mut tmp = Ruta::de(path)?;
    tmp.agregar(b".guardando~")?;
    let fd = crear(tmp.con_cero(), modo)?;
    let escrito = escribir_todo(fd, datos).and_then(|_| fsync(fd));
    let cerrado = close(fd);
    if let Err(e) = escrito.and(cerrado) {
        let _ = borrar(tmp.con_cero());
        return Err(e);
    }
    let destino = Ruta::de(path)?;
    renombrar(tmp.con_cero(), destino.con_cero())
}

/// Lee un archivo entero en `buf`. Error `EFBIG` (27) si no entra.
pub fn leer_archivo(path: &[u8], buf: &mut [u8]) -> Res<usize> {
    let fd = open(path, O_RDONLY | O_CLOEXEC)?;
    let r = (|| {
        let n = leer_hasta(fd, buf)?;
        if n == buf.len() {
            // ¿Quedó algo sin leer?
            let mut uno = [0u8; 1];
            if leer_hasta(fd, &mut uno)? > 0 {
                return Err(Errno(27));
            }
        }
        Ok(n)
    })();
    let _ = close(fd);
    r
}

// ── Red: TCP sobre IPv4 ─────────────────────────────────────────────────

/// Lee "192.168.0.10" → [192, 168, 0, 10].
pub fn leer_ipv4(texto: &[u8]) -> Option<[u8; 4]> {
    let mut ip = [0u8; 4];
    let mut i = 0;
    let mut valor: u32 = 0;
    let mut digitos = 0;
    for &c in texto {
        match c {
            b'0'..=b'9' => {
                valor = valor * 10 + (c - b'0') as u32;
                digitos += 1;
                if valor > 255 || digitos > 3 {
                    return None;
                }
            }
            b'.' => {
                if digitos == 0 || i == 3 {
                    return None;
                }
                ip[i] = valor as u8;
                i += 1;
                valor = 0;
                digitos = 0;
            }
            _ => return None,
        }
    }
    if digitos == 0 || i != 3 {
        return None;
    }
    ip[3] = valor as u8;
    Some(ip)
}

/// Conecta por TCP a `ip:puerto`. `timeout_ms` acota la conexión y cada envío
/// (0 = sin límite). Devuelve el fd del socket (se escribe con `escribir_todo`).
pub fn tcp_conectar(ip: [u8; 4], puerto: u16, timeout_ms: u32) -> Res<i32> {
    const AF_INET: usize = 2;
    const SOCK_STREAM: usize = 1;
    const SOCK_CLOEXEC: usize = 0o2000000;
    const SOL_SOCKET: usize = 1;
    const SO_SNDTIMEO: usize = 21;
    const SO_RCVTIMEO: usize = 20;
    let fd = check(unsafe { syscall6(nr::SOCKET, AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0, 0, 0, 0) })? as i32;
    if timeout_ms > 0 {
        // struct timeval { i64 sec; i64 usec; } (en Linux, SO_SNDTIMEO también acota connect).
        let tv = [(timeout_ms / 1000) as i64, ((timeout_ms % 1000) * 1000) as i64];
        for opcion in [SO_SNDTIMEO, SO_RCVTIMEO] {
            if let Err(e) = check(unsafe { syscall6(nr::SETSOCKOPT, fd as usize, SOL_SOCKET, opcion, tv.as_ptr() as usize, 16, 0) }) {
                let _ = close(fd);
                return Err(e);
            }
        }
    }
    // struct sockaddr_in { u16 familia; u16 puerto (big endian); u8 ip[4]; u8 cero[8]; }
    let mut dir = [0u8; 16];
    dir[..2].copy_from_slice(&(AF_INET as u16).to_ne_bytes());
    dir[2..4].copy_from_slice(&puerto.to_be_bytes());
    dir[4..8].copy_from_slice(&ip);
    loop {
        match check(unsafe { syscall6(nr::CONNECT, fd as usize, dir.as_ptr() as usize, 16, 0, 0, 0) }) {
            Ok(_) => return Ok(fd),
            Err(Errno(EINTR)) => continue,
            // EINPROGRESS (115) por timeout de SO_SNDTIMEO: se informa como timeout.
            Err(Errno(115)) => {
                let _ = close(fd);
                return Err(Errno(ETIMEDOUT));
            }
            Err(e) => {
                let _ = close(fd);
                return Err(e);
            }
        }
    }
}

// ── Sockets locales (los de un servidor de ventanas) ───────────────────────

/// Conecta a un socket local (AF_UNIX) por su ruta. Devuelve el fd.
pub fn unix_conectar(ruta: &[u8]) -> Res<i32> {
    const AF_UNIX: usize = 1;
    const SOCK_STREAM: usize = 1;
    const SOCK_CLOEXEC: usize = 0o2000000;
    // struct sockaddr_un { u16 familia; u8 ruta[108]; }: la ruta termina en cero.
    let mut dir = [0u8; 110];
    if ruta.len() >= 108 {
        return Err(Errno(ENAMETOOLONG));
    }
    dir[..2].copy_from_slice(&(AF_UNIX as u16).to_ne_bytes());
    dir[2..2 + ruta.len()].copy_from_slice(ruta);
    let fd = check(unsafe { syscall6(nr::SOCKET, AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, 0, 0, 0) })? as i32;
    loop {
        match check(unsafe { syscall6(nr::CONNECT, fd as usize, dir.as_ptr() as usize, 2 + ruta.len() + 1, 0, 0, 0) }) {
            Ok(_) => return Ok(fd),
            Err(Errno(EINTR)) => continue,
            Err(e) => {
                let _ = close(fd);
                return Err(e);
            }
        }
    }
}

/// `struct iovec`: un tramo de memoria.
#[repr(C)]
struct Iovec {
    base: *const u8,
    largo: usize,
}

/// `struct msghdr` (sin dirección: el socket ya está conectado).
#[repr(C)]
struct Msghdr {
    nombre: *const u8,
    largo_nombre: u32,
    iov: *const Iovec,
    cuantos_iov: usize,
    control: *mut u8,
    largo_control: usize,
    banderas: i32,
}

/// Lo que mide la cabecera de un mensaje de control (`struct cmsghdr`) y su alineación.
const CMSG_CABECERA: usize = core::mem::size_of::<usize>() + 8;
const CMSG_ALINEA: usize = core::mem::size_of::<usize>();
const SOL_SOCKET: i32 = 1;
const SCM_RIGHTS: i32 = 1;
const MSG_DONTWAIT: usize = 0x40;
const MSG_NOSIGNAL: usize = 0x4000;
const MSG_CMSG_CLOEXEC: usize = 0x4000_0000;

/// Hasta cuántos fd se reciben en un mensaje.
pub const MAX_FD_RECIBIDOS: usize = 8;

/// Envía `datos` por un socket local y, si hay, el fd `fd_extra` junto (SCM_RIGHTS). Devuelve
/// cuántos bytes salieron.
pub fn enviar_con_fd(fd: i32, datos: &[u8], fd_extra: Option<i32>) -> Res<usize> {
    let iov = Iovec { base: datos.as_ptr(), largo: datos.len() };
    let mut control = [0u8; CMSG_CABECERA + 8];
    let mut msg = Msghdr { nombre: core::ptr::null(), largo_nombre: 0, iov: &iov, cuantos_iov: 1, control: core::ptr::null_mut(), largo_control: 0, banderas: 0 };
    if let Some(extra) = fd_extra {
        let largo = CMSG_CABECERA + 4;
        control[..CMSG_ALINEA].copy_from_slice(&largo.to_ne_bytes()[..CMSG_ALINEA]);
        control[CMSG_ALINEA..CMSG_ALINEA + 4].copy_from_slice(&SOL_SOCKET.to_ne_bytes());
        control[CMSG_ALINEA + 4..CMSG_ALINEA + 8].copy_from_slice(&SCM_RIGHTS.to_ne_bytes());
        control[CMSG_CABECERA..CMSG_CABECERA + 4].copy_from_slice(&extra.to_ne_bytes());
        msg.control = control.as_mut_ptr();
        msg.largo_control = (largo + CMSG_ALINEA - 1) / CMSG_ALINEA * CMSG_ALINEA;
    }
    loop {
        match check(unsafe { syscall6(nr::SENDMSG, fd as usize, &msg as *const Msghdr as usize, MSG_NOSIGNAL, 0, 0, 0) }) {
            Err(Errno(EINTR)) => continue,
            r => return r,
        }
    }
}

/// Recibe lo que haya en un socket local sin esperar: los bytes en `buf` y los fd que lleguen
/// en `fds`. Devuelve (bytes, fd). `Err(EAGAIN)` si no hay nada; `Ok((0, 0))` si se cerró.
pub fn recibir_con_fds(fd: i32, buf: &mut [u8], fds: &mut [i32; MAX_FD_RECIBIDOS]) -> Res<(usize, usize)> {
    let iov = Iovec { base: buf.as_mut_ptr(), largo: buf.len() };
    // Alineado como `usize`: ahí van las cabeceras.
    let mut control = [0usize; (CMSG_CABECERA + 4 * MAX_FD_RECIBIDOS).div_ceil(8) + 1];
    let largo_control = core::mem::size_of_val(&control);
    let mut msg = Msghdr { nombre: core::ptr::null(), largo_nombre: 0, iov: &iov, cuantos_iov: 1, control: control.as_mut_ptr() as *mut u8, largo_control, banderas: 0 };
    let n = loop {
        match check(unsafe { syscall6(nr::RECVMSG, fd as usize, &mut msg as *mut Msghdr as usize, MSG_DONTWAIT | MSG_CMSG_CLOEXEC, 0, 0, 0) }) {
            Err(Errno(EINTR)) => continue,
            r => break r?,
        }
    };
    // Los fd, de los mensajes de control SCM_RIGHTS.
    let mut k = 0;
    // SAFETY: `control` mide `largo_control` bytes y el kernel dejó `msg.largo_control` válidos.
    let bytes = unsafe { core::slice::from_raw_parts(control.as_ptr() as *const u8, msg.largo_control.min(largo_control)) };
    let mut i = 0;
    while i + CMSG_CABECERA <= bytes.len() {
        let mut largo = [0u8; 8];
        largo[..CMSG_ALINEA].copy_from_slice(&bytes[i..i + CMSG_ALINEA]);
        let largo = usize::from_ne_bytes(largo);
        let nivel = i32::from_ne_bytes([bytes[i + CMSG_ALINEA], bytes[i + CMSG_ALINEA + 1], bytes[i + CMSG_ALINEA + 2], bytes[i + CMSG_ALINEA + 3]]);
        let tipo = i32::from_ne_bytes([bytes[i + CMSG_ALINEA + 4], bytes[i + CMSG_ALINEA + 5], bytes[i + CMSG_ALINEA + 6], bytes[i + CMSG_ALINEA + 7]]);
        if largo < CMSG_CABECERA || i + largo > bytes.len() {
            break;
        }
        if nivel == SOL_SOCKET && tipo == SCM_RIGHTS {
            let mut j = i + CMSG_CABECERA;
            while j + 4 <= i + largo {
                let f = i32::from_ne_bytes([bytes[j], bytes[j + 1], bytes[j + 2], bytes[j + 3]]);
                if k < MAX_FD_RECIBIDOS {
                    fds[k] = f;
                    k += 1;
                } else {
                    // No entra: se cierra, para no perderlo abierto.
                    let _ = close(f);
                }
                j += 4;
            }
        }
        i += (largo + CMSG_ALINEA - 1) / CMSG_ALINEA * CMSG_ALINEA;
    }
    Ok((n, k))
}

/// Un archivo en memoria, sin nombre en el disco (memfd_create): para compartir píxeles.
pub fn memfd_crear(nombre: &[u8]) -> Res<i32> {
    const MFD_CLOEXEC: usize = 1;
    let mut c = [0u8; 64];
    let n = nombre.len().min(63);
    c[..n].copy_from_slice(&nombre[..n]);
    check(unsafe { syscall6(nr::MEMFD_CREATE, c.as_ptr() as usize, MFD_CLOEXEC, 0, 0, 0, 0) }).map(|f| f as i32)
}

/// El número del usuario que corre el programa (getuid): por ejemplo, para presentarse en
/// D-Bus. No falla nunca.
pub fn usuario() -> u32 {
    // SAFETY: getuid no toma argumentos ni toca memoria.
    unsafe { syscall6(nr::GETUID, 0, 0, 0, 0, 0, 0) as u32 }
}

/// Avisa al otro extremo que no se enviará más (shutdown de escritura).
pub fn cerrar_envio(fd: i32) -> Res<()> {
    check(unsafe { syscall6(nr::SHUTDOWN, fd as usize, 1, 0, 0, 0, 0) }).map(|_| ())
}

// ── Salida de diagnóstico (fd 2) ────────────────────────────────────────

/// Escritor `core::fmt` sobre stderr: `write!(Stderr, "x = {}", x)`.
pub struct Stderr;

impl core::fmt::Write for Stderr {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let mut b = s.as_bytes();
        while !b.is_empty() {
            match write(2, b) {
                Ok(0) => break,
                Ok(n) => b = &b[n..],
                Err(e) if e.0 == EINTR => continue,
                Err(_) => break,
            }
        }
        Ok(())
    }
}

// ── Futex (intra-proceso: flag PRIVATE) ─────────────────────────────────

const FUTEX_WAIT_PRIVATE: usize = 128;
const FUTEX_WAKE_PRIVATE: usize = 129;

/// Duerme mientras `*addr == esperado`. Puede volver sin motivo (EINTR/espurio):
/// el llamante siempre debe re-comprobar la condición en un bucle.
pub fn futex_wait(addr: &AtomicU32, esperado: u32) {
    unsafe {
        syscall6(
            nr::FUTEX,
            addr as *const _ as usize,
            FUTEX_WAIT_PRIVATE,
            esperado as usize,
            0,
            0,
            0,
        )
    };
}

pub fn futex_wake(addr: &AtomicU32, n: i32) {
    unsafe {
        syscall6(
            nr::FUTEX,
            addr as *const _ as usize,
            FUTEX_WAKE_PRIVATE,
            n as usize,
            0,
            0,
            0,
        )
    };
}

pub fn exit(code: i32) -> ! {
    unsafe { syscall6(nr::EXIT_GROUP, code as usize, 0, 0, 0, 0, 0) };
    loop {}
}

#[cfg(test)]
mod tests {
    use super::*;

    extern crate std;

    /// Carpeta temporal propia de cada test (se borra al final).
    fn carpeta_tmp(nombre: &str) -> Ruta {
        let base = std::env::temp_dir();
        let mut r = Ruta::de(base.to_str().unwrap().as_bytes()).unwrap();
        r.unir(std::format!("rg-kernel-{}-{}", nombre, std::process::id()).as_bytes()).unwrap();
        let _ = std::fs::remove_dir_all(std::str::from_utf8(r.como_bytes()).unwrap());
        crear_carpeta(r.con_cero(), 0o755).unwrap();
        r
    }

    fn quitar(r: &Ruta) {
        let _ = std::fs::remove_dir_all(std::str::from_utf8(r.como_bytes()).unwrap());
    }

    #[test]
    fn guardar_leer_listar_renombrar_borrar() {
        let dir = carpeta_tmp("archivos");
        let mut a = dir.clone();
        a.unir(b"pieza.nc").unwrap();
        // Guardado seguro, y de nuevo encima (reemplaza sin dejar temporales).
        guardar_seguro(a.con_cero(), b"G0 X0\n", 0o644).unwrap();
        guardar_seguro(a.con_cero(), b"G0 X0\nG1 X10 F100\n", 0o644).unwrap();
        let mut buf = [0u8; 64];
        let n = leer_archivo(a.con_cero(), &mut buf).unwrap();
        assert_eq!(&buf[..n], b"G0 X0\nG1 X10 F100\n");
        let e = estado(a.con_cero()).unwrap();
        assert_eq!((e.tamano, e.tipo), (n as u64, TipoEntrada::Archivo));
        assert!(e.modificado > 1_600_000_000);
        // Buffer chico: avisa que no entra.
        assert_eq!(leer_archivo(a.con_cero(), &mut [0u8; 4]), Err(Errno(27)));

        let mut sub = dir.clone();
        sub.unir(b"programas").unwrap();
        crear_carpeta(sub.con_cero(), 0o755).unwrap();
        assert_eq!(crear_carpeta(sub.con_cero(), 0o755), Err(Errno(EEXIST)));
        assert_eq!(estado(sub.con_cero()).unwrap().tipo, TipoEntrada::Carpeta);

        let mut vistos = std::vec::Vec::new();
        listar_carpeta(dir.con_cero(), |nombre, tipo| vistos.push((std::string::String::from_utf8(nombre.to_vec()).unwrap(), tipo))).unwrap();
        vistos.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(vistos, [("pieza.nc".into(), TipoEntrada::Archivo), ("programas".into(), TipoEntrada::Carpeta)]);

        let mut b = sub.clone();
        b.unir(b"movida.nc").unwrap();
        renombrar(a.con_cero(), b.con_cero()).unwrap();
        assert_eq!(estado(a.con_cero()), Err(Errno(ENOENT)));
        let fd = open(b.con_cero(), O_RDONLY).unwrap();
        assert_eq!(estado_fd(fd).unwrap().tamano, n as u64);
        assert_eq!(lseek(fd, 0, 2), Ok(n as u64));
        close(fd).unwrap();
        borrar(b.con_cero()).unwrap();
        borrar_carpeta(sub.con_cero()).unwrap();
        quitar(&dir);
    }

    #[test]
    fn listar_muchas_entradas() {
        // Más de lo que entra en un bloque de 4 KiB de getdents64.
        let dir = carpeta_tmp("muchas");
        for i in 0..300 {
            let mut r = dir.clone();
            r.unir(std::format!("archivo_con_nombre_largo_{i:04}.nc").as_bytes()).unwrap();
            close(crear(r.con_cero(), 0o644).unwrap()).unwrap();
        }
        let mut cuenta = 0;
        listar_carpeta(dir.con_cero(), |_, _| cuenta += 1).unwrap();
        assert_eq!(cuenta, 300);
        quitar(&dir);
    }

    #[test]
    fn rutas_fijas() {
        let mut r = Ruta::de(b"/media/usb\0").unwrap();
        r.unir(b"pieza.nc").unwrap();
        assert_eq!(r.con_cero(), b"/media/usb/pieza.nc\0");
        assert!(Ruta::de(b"a\0b").is_err());
        assert!(Ruta::de(&[b'a'; RUTA_MAX]).is_err());
    }

    #[test]
    fn ipv4() {
        assert_eq!(leer_ipv4(b"192.168.0.10"), Some([192, 168, 0, 10]));
        for malo in [&b"256.0.0.1"[..], b"1.2.3", b"1.2.3.4.5", b"1..2.3", b"a.b.c.d", b"", b"1.2.3.0001"] {
            assert_eq!(leer_ipv4(malo), None, "{:?}", std::str::from_utf8(malo));
        }
    }

    #[test]
    fn tcp_envia_un_programa() {
        use std::io::Read;
        let servidor = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = servidor.local_addr().unwrap().port();
        let recibir = std::thread::spawn(move || {
            let (mut c, _) = servidor.accept().unwrap();
            let mut v = std::vec::Vec::new();
            c.read_to_end(&mut v).unwrap();
            v
        });
        let fd = tcp_conectar([127, 0, 0, 1], puerto, 2000).unwrap();
        escribir_todo(fd, b"%\nG0 X0\nM30\n%\n").unwrap();
        cerrar_envio(fd).unwrap();
        close(fd).unwrap();
        assert_eq!(recibir.join().unwrap(), b"%\nG0 X0\nM30\n%\n");
        // Puerto cerrado: conexión rechazada. Otra prueba en paralelo puede tomar justo el puerto
        // que se soltó: se prueba con varios (alguno tiene que rechazar).
        let rechazada = (0..8).any(|_| {
            let libre = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            match tcp_conectar([127, 0, 0, 1], libre, 2000) {
                Err(e) => e == Errno(ECONNREFUSED),
                Ok(fd) => close(fd).is_err(),
            }
        });
        assert!(rechazada);
    }

    #[test]
    fn reloj_monotono() {
        let a = monotonic_ns();
        sleep_ns(2_000_000);
        let b = monotonic_ns();
        assert!(b >= a + 2_000_000);
    }

    #[test]
    fn abrir_y_leer_dev_zero() {
        let fd = open(b"/dev/zero\0", O_RDONLY).unwrap();
        let mut buf = [1u8; 8];
        assert_eq!(read(fd, &mut buf), Ok(8));
        assert_eq!(buf, [0; 8]);
        close(fd).unwrap();
        assert_eq!(open(b"/no/existe\0", O_RDONLY), Err(Errno(2)));
    }

    /// El ciclo del banco en miniatura: registrar el fd, dormir sin datos
    /// (timeout 0 = nada), escribir y despertar con el dato de ida y vuelta.
    #[test]
    fn epoll_despierta_con_pipe() {
        let mut fds = [0i32; 2];
        pipe2(&mut fds, 0).unwrap();
        let ep = epoll_crear().unwrap();
        epoll_agregar(ep, fds[0], 77).unwrap();

        // Sin datos y timeout 0: nada listo, no bloquea.
        let mut evs = [EpollEvento::nuevo(); 4];
        assert_eq!(epoll_esperar(ep, &mut evs, 0).unwrap(), 0);

        // Con datos: EPOLLIN y el dato registrado.
        write(fds[1], b"x").unwrap();
        let n = epoll_esperar(ep, &mut evs, 100).unwrap();
        assert_eq!(n, 1);
        assert_eq!(evs[0].dato, 77);
        assert_ne!(evs[0].eventos & EPOLLIN, 0);

        close(ep).unwrap();
        close(fds[0]).unwrap();
        close(fds[1]).unwrap();
    }
}
