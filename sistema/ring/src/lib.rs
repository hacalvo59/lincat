//! ring: anillo SPSC sin bloqueos. Un productor y un consumidor.
#![no_std]

use core::cell::UnsafeCell;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::*};

#[repr(align(64))]
struct Pad<T>(T);

/// `N` debe ser potencia de 2 (se comprueba en compilación).
pub struct Ring<T: Copy, const N: usize> {
    head: Pad<AtomicUsize>, // lo escribe el productor
    tail: Pad<AtomicUsize>, // lo escribe el consumidor
    perdidos: Pad<AtomicU32>,
    buf: UnsafeCell<[MaybeUninit<T>; N]>,
}

// SAFETY: head/tail garantizan que productor y consumidor nunca tocan el mismo slot.
unsafe impl<T: Copy + Send, const N: usize> Sync for Ring<T, N> {}
unsafe impl<T: Copy + Send, const N: usize> Send for Ring<T, N> {}

impl<T: Copy, const N: usize> Ring<T, N> {
    const OK: () = assert!(N > 0 && N.is_power_of_two());

    pub const fn new() -> Self {
        let () = Self::OK; // fuerza la evaluación de la aserción
        Self {
            head: Pad(AtomicUsize::new(0)),
            tail: Pad(AtomicUsize::new(0)),
            perdidos: Pad(AtomicU32::new(0)),
            buf: UnsafeCell::new(unsafe { MaybeUninit::<[MaybeUninit<T>; N]>::uninit().assume_init() }),
        }
    }

    #[inline]
    fn slot(&self, i: usize) -> *mut MaybeUninit<T> {
        // Puntero crudo al slot: nunca se crea un &mut al array completo.
        unsafe { (self.buf.get() as *mut MaybeUninit<T>).add(i & (N - 1)) }
    }

    /// Solo el productor. No bloquea. `false` si está lleno (y cuenta la pérdida).
    pub fn push(&self, v: T) -> bool {
        let h = self.head.0.load(Relaxed);
        let t = self.tail.0.load(Acquire);
        if h.wrapping_sub(t) == N {
            self.perdidos.0.fetch_add(1, Relaxed);
            return false;
        }
        unsafe { self.slot(h).write(MaybeUninit::new(v)) };
        self.head.0.store(h.wrapping_add(1), Release);
        true
    }

    /// Solo el productor. Publica `a` y `b` juntos: el consumidor ve los dos
    /// o ninguno (una sola escritura de `head`). `false` si no hay lugar para
    /// los dos (y cuenta las dos pérdidas).
    pub fn push_par(&self, a: T, b: T) -> bool {
        let h = self.head.0.load(Relaxed);
        let t = self.tail.0.load(Acquire);
        if N < 2 || N - h.wrapping_sub(t) < 2 {
            self.perdidos.0.fetch_add(2, Relaxed);
            return false;
        }
        unsafe {
            self.slot(h).write(MaybeUninit::new(a));
            self.slot(h.wrapping_add(1)).write(MaybeUninit::new(b));
        }
        self.head.0.store(h.wrapping_add(2), Release);
        true
    }

    /// Solo el consumidor. Mira el elemento `k` posiciones adelante sin sacar nada.
    pub fn peek_en(&self, k: usize) -> Option<T> {
        let t = self.tail.0.load(Relaxed);
        let h = self.head.0.load(Acquire);
        if h.wrapping_sub(t) <= k {
            return None;
        }
        // SAFETY: el slot t+k fue escrito por el productor (Acquire sobre head).
        Some(unsafe { self.slot(t.wrapping_add(k)).read().assume_init() })
    }

    /// Solo el consumidor.
    pub fn pop(&self) -> Option<T> {
        let t = self.tail.0.load(Relaxed);
        let h = self.head.0.load(Acquire);
        if t == h {
            return None;
        }
        let v = unsafe { self.slot(t).read().assume_init() };
        self.tail.0.store(t.wrapping_add(1), Release);
        Some(v)
    }

    /// Solo el consumidor. Mira el próximo elemento sin sacarlo.
    pub fn peek(&self) -> Option<T> {
        let t = self.tail.0.load(Relaxed);
        let h = self.head.0.load(Acquire);
        if t == h {
            return None;
        }
        // SAFETY: t != h ⇒ el slot fue escrito por el productor (Acquire sobre head)
        // y no se reescribe hasta que el consumidor avance tail.
        Some(unsafe { self.slot(t).read().assume_init() })
    }

    /// Solo el consumidor. Hasta dónde publicó el productor (para cortar una vuelta: lo de
    /// después del corte espera a la próxima).
    pub fn corte(&self) -> usize {
        self.head.0.load(Acquire)
    }

    /// Solo el consumidor. Cuántos quedan antes del corte `c`.
    pub fn antes_del_corte(&self, c: usize) -> usize {
        c.wrapping_sub(self.tail.0.load(Relaxed)).min(N)
    }

    /// Solo el consumidor. El próximo, si está antes del corte `c` (de [`corte`](Self::corte)).
    pub fn pop_antes(&self, c: usize) -> Option<T> {
        let t = self.tail.0.load(Relaxed);
        let antes = c.wrapping_sub(t);
        if antes == 0 || antes > N {
            return None;
        }
        // SAFETY: t está antes del corte, que el productor ya publicó (Acquire en `corte`).
        let v = unsafe { self.slot(t).read().assume_init() };
        self.tail.0.store(t.wrapping_add(1), Release);
        Some(v)
    }

    pub fn len(&self) -> usize {
        self.head.0.load(Acquire).wrapping_sub(self.tail.0.load(Acquire))
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn perdidos(&self) -> u32 {
        self.perdidos.0.load(Relaxed)
    }
}

impl<T: Copy, const N: usize> Default for Ring<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn el_par_entra_entero_o_no_entra() {
        let r: Ring<u32, 4> = Ring::new();
        assert!(r.push(1));
        assert!(r.push(2));
        assert!(r.push_par(3, 4), "justo dos lugares");
        assert!(!r.push_par(5, 6), "lleno: ninguno de los dos");
        assert_eq!(r.perdidos(), 2);
        assert_eq!(r.pop(), Some(1));
        assert!(!r.push_par(5, 6), "un solo lugar no alcanza para el par");
        assert_eq!(r.len(), 3, "no quedó medio par adentro");
        assert_eq!(r.peek_en(1), Some(3));
        assert_eq!(r.peek_en(2), Some(4));
        assert_eq!(r.peek_en(3), None);
        assert_eq!([r.pop(), r.pop(), r.pop(), r.pop()], [Some(2), Some(3), Some(4), None]);
    }

    #[test]
    fn llena_y_vacia() {
        let r: Ring<u32, 4> = Ring::new();
        for i in 0..4 {
            assert!(r.push(i));
        }
        assert!(!r.push(99));
        assert_eq!(r.perdidos(), 1);
        for i in 0..4 {
            assert_eq!(r.pop(), Some(i));
        }
        assert_eq!(r.pop(), None);
    }

    #[test]
    fn peek_no_consume() {
        let r: Ring<u32, 4> = Ring::new();
        assert_eq!(r.peek(), None);
        r.push(7);
        assert_eq!(r.peek(), Some(7));
        assert_eq!(r.len(), 1);
        assert_eq!(r.pop(), Some(7));
        assert_eq!(r.peek(), None);
    }

    #[test]
    fn dos_hilos_orden_y_sin_perdidas() {
        static R: Ring<u64, 64> = Ring::new();
        const TOTAL: u64 = 200_000;
        let prod = std::thread::spawn(|| {
            let mut i = 0;
            while i < TOTAL {
                if R.push(i) {
                    i += 1;
                } else {
                    std::thread::yield_now();
                }
            }
        });
        let mut esperado = 0;
        while esperado < TOTAL {
            if let Some(v) = R.pop() {
                assert_eq!(v, esperado);
                esperado += 1;
            } else {
                std::thread::yield_now();
            }
        }
        prod.join().unwrap();
        assert!(R.is_empty());
    }

    #[test]
    fn el_corte_deja_lo_nuevo_para_la_proxima_vuelta() {
        let r: Ring<u32, 8> = Ring::new();
        r.push(1);
        r.push(2);
        let c = r.corte();
        r.push(3); // llegó después del corte
        assert_eq!(r.antes_del_corte(c), 2);
        assert_eq!((r.pop_antes(c), r.pop_antes(c), r.pop_antes(c)), (Some(1), Some(2), None));
        assert_eq!(r.pop_antes(r.corte()), Some(3), "en la vuelta siguiente");
        // Dando la vuelta al anillo varias veces.
        for v in 0..40 {
            r.push(v);
            assert_eq!(r.pop_antes(r.corte()), Some(v));
        }
    }
}
