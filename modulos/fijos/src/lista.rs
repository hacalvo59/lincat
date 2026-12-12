//! Lista de capacidad fija (sin alloc), para los registros de configuración.

/// Hasta `N` elementos `Copy`. Agregar a una lista llena devuelve el elemento.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ListaFija<T: Copy, const N: usize> {
    datos: [Option<T>; N],
    n: usize,
}

impl<T: Copy, const N: usize> ListaFija<T, N> {
    pub const fn nueva() -> Self {
        Self { datos: [None; N], n: 0 }
    }

    /// Lista con los elementos dados (los que no entran se ignoran).
    pub fn de(elementos: &[T]) -> Self {
        let mut l = Self::nueva();
        for e in elementos {
            let _ = l.agregar(*e);
        }
        l
    }

    pub fn agregar(&mut self, e: T) -> Result<(), T> {
        if self.n == N {
            return Err(e);
        }
        self.datos[self.n] = Some(e);
        self.n += 1;
        Ok(())
    }

    pub const fn len(&self) -> usize {
        self.n
    }

    pub const fn esta_vacia(&self) -> bool {
        self.n == 0
    }

    pub const fn capacidad(&self) -> usize {
        N
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> + '_ {
        self.datos[..self.n].iter().flatten()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> + '_ {
        self.datos[..self.n].iter_mut().flatten()
    }
}

impl<T: Copy, const N: usize> Default for ListaFija<T, N> {
    fn default() -> Self {
        Self::nueva()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn llena_devuelve_el_elemento() {
        let mut l: ListaFija<u32, 2> = ListaFija::nueva();
        assert_eq!(l.agregar(1), Ok(()));
        assert_eq!(l.agregar(2), Ok(()));
        assert_eq!(l.agregar(3), Err(3));
        assert_eq!(l.len(), 2);
        assert!(l.iter().copied().eq([1, 2]));
    }
}
