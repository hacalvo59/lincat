//! Lectura de G-code línea a línea, sin alloc.
//!
//! Cada línea de texto se convierte en un registro fijo (`LineaGcode`, hasta
//! `MAX_PALABRAS` palabras). Un programa de millones de líneas se procesa en
//! *streaming* con `Lineas`, sin cargarlo entero en memoria estructurada.
//!
//! Reglas: comentarios entre paréntesis y desde `;` hasta el final; líneas
//! vacías y `%` se ignoran; `N123` es el número de bloque; las letras se pasan
//! a mayúscula; los valores se leen en decimal exacto (Q64.64).

use core::fmt;
use motor::q64::Q64;

/// Palabras por línea (letra + valor).
pub const MAX_PALABRAS: usize = 24;

/// Una palabra: letra y valor ("X12.5" → ('X', 12.5)).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Palabra {
    pub letra: u8,
    pub valor: Q64,
}

/// Una línea de G-code ya leída. Registro de tamaño fijo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct LineaGcode {
    /// Número de línea en el texto (1 = primera).
    pub numero_linea: u32,
    /// Número de bloque `N`, si tiene.
    pub numero_bloque: Option<u32>,
    palabras: [Palabra; MAX_PALABRAS],
    n: u8,
}

impl LineaGcode {
    pub const fn vacia(numero_linea: u32) -> Self {
        Self {
            numero_linea,
            numero_bloque: None,
            palabras: [Palabra { letra: 0, valor: Q64::CERO }; MAX_PALABRAS],
            n: 0,
        }
    }

    pub fn palabras(&self) -> &[Palabra] {
        &self.palabras[..self.n as usize]
    }

    /// Último valor de la letra en la línea.
    pub fn valor(&self, letra: u8) -> Option<Q64> {
        let letra = letra.to_ascii_uppercase();
        self.palabras().iter().rev().find(|p| p.letra == letra).map(|p| p.valor)
    }

    /// Todos los valores de una letra, en orden (p. ej. varios G en un bloque).
    pub fn codigos(&self, letra: u8) -> impl Iterator<Item = Q64> + '_ {
        let letra = letra.to_ascii_uppercase();
        self.palabras().iter().filter(move |p| p.letra == letra).map(|p| p.valor)
    }

    /// ¿Trae alguna cota de eje?
    pub fn tiene_coordenadas(&self) -> bool {
        self.palabras().iter().any(|p| matches!(p.letra, b'X' | b'Y' | b'Z' | b'A' | b'B' | b'C' | b'U' | b'V' | b'W'))
    }

    pub fn esta_vacia(&self) -> bool {
        self.n == 0 && self.numero_bloque.is_none()
    }

    fn agregar(&mut self, p: Palabra) -> Result<(), TipoErrorGcode> {
        if self.n as usize >= MAX_PALABRAS {
            return Err(TipoErrorGcode::DemasiadasPalabras);
        }
        self.palabras[self.n as usize] = p;
        self.n += 1;
        Ok(())
    }

    /// La misma línea leída en otros ejes (ver [`Ejes`]): las cotas X Y Z van al eje que les
    /// toca con su signo (y su corrimiento si son absolutas), los centros I J K igual sin
    /// corrimiento, la R del ciclo fijo (`en_ciclo`) como cota del eje de la herramienta, el plano
    /// G17/G18/G19 al suyo, y si la vuelta es un espejo, G2 ↔ G3 y G41 ↔ G42. Lo demás no cambia.
    pub fn en_ejes(&self, e: &Ejes, absoluto: bool, en_ciclo: bool) -> LineaGcode {
        let mut l = *self;
        let espejo = e.espejo();
        let g = |v: i64| Q64::de_entero(v);
        for p in l.palabras[..l.n as usize].iter_mut() {
            match p.letra {
                b'X' | b'Y' | b'Z' => {
                    if let Some((i, signo, corrimiento)) = e.de_maquina(p.letra - b'X') {
                        p.letra = b'X' + i;
                        p.valor = signo * p.valor + if absoluto { corrimiento } else { Q64::CERO };
                    }
                }
                b'I' | b'J' | b'K' => {
                    if let Some((i, signo, _)) = e.de_maquina(p.letra - b'I') {
                        p.letra = b'I' + i;
                        p.valor = signo * p.valor;
                    }
                }
                b'R' if en_ciclo => {
                    let (_, signo, corrimiento) = e.ejes[2];
                    p.valor = if signo < 0 { -p.valor } else { p.valor } + if absoluto { corrimiento } else { Q64::CERO };
                }
                b'G' => {
                    let v = p.valor;
                    let normal = if v == g(17) { Some(2) } else if v == g(18) { Some(1) } else if v == g(19) { Some(0) } else { None };
                    if let Some((i, _, _)) = normal.and_then(|n| e.de_maquina(n)) {
                        p.valor = g([19, 18, 17][i as usize]);
                    } else if espejo {
                        p.valor = match () {
                            _ if v == g(2) => g(3),
                            _ if v == g(3) => g(2),
                            _ if v == g(41) => g(42),
                            _ if v == g(42) => g(41),
                            _ => v,
                        };
                    }
                }
                _ => {}
            }
        }
        l
    }
}

/// Una vuelta de ejes: cada eje de llegada (0 X, 1 Y, 2 Z) sale de un eje de la máquina, con su
/// signo y su corrimiento (llegada = signo · máquina + corrimiento). Sirve para leer un programa
/// escrito de costado (un canto con cabezal o con una mecha horizontal) como si la cara estuviera
/// arriba: así lo recorren la vista y el simulador, que miran desde arriba. Los tres ejes de la
/// máquina tienen que estar una vez cada uno ([`Ejes::nueva`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Ejes {
    pub ejes: [(u8, i8, Q64); 3],
}

impl Ejes {
    /// `None` si los ejes de la máquina no son X, Y y Z una vez cada uno, o un signo no es ±1.
    pub fn nueva(ejes: [(u8, i8, Q64); 3]) -> Option<Ejes> {
        let mut vistos = [false; 3];
        for &(j, s, _) in &ejes {
            if j > 2 || vistos[j as usize] || (s != 1 && s != -1) {
                return None;
            }
            vistos[j as usize] = true;
        }
        Some(Ejes { ejes })
    }

    /// El eje de llegada que sale del eje `j` de la máquina, con su signo y su corrimiento.
    fn de_maquina(&self, j: u8) -> Option<(u8, Q64, Q64)> {
        self.ejes.iter().position(|e| e.0 == j).map(|i| (i as u8, Q64::de_entero(self.ejes[i].1 as i64), self.ejes[i].2))
    }

    /// ¿La Z de llegada mira al lado negativo de su eje? Entonces un giro horario visto desde la
    /// máquina es antihorario visto desde la llegada.
    pub const fn espejo(&self) -> bool {
        self.ejes[2].1 < 0
    }
}

/// Qué salió mal al leer una línea.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoErrorGcode {
    CaracterInesperado(char),
    FaltaNumero(char),
    NumeroInvalido(char),
    NumeroBloqueInvalido,
    DemasiadasPalabras,
    /// `M98 P<n>`: no hay ningún `O<n>` en el programa.
    SubprogramaNoEsta(u32),
    /// `M98` sin el número del subprograma (`P`).
    LlamadaSinNumero,
    /// Un `O<n>` que no termina con `M99`.
    SubprogramaSinFin(u32),
    /// Subprogramas que se llaman unos a otros más hondo que [`MAX_LLAMADAS`].
    DemasiadasLlamadas,
    /// `M99` sin un `M98` que lo haya llamado.
    VueltaSinLlamada,
}

/// Error de lectura con su número de línea.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ErrorGcode {
    pub linea: u32,
    pub tipo: TipoErrorGcode,
}

impl fmt::Display for ErrorGcode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "línea {}: ", self.linea)?;
        match self.tipo {
            TipoErrorGcode::CaracterInesperado(c) => write!(f, "carácter inesperado '{c}'"),
            TipoErrorGcode::FaltaNumero(c) => write!(f, "falta número después de '{c}'"),
            TipoErrorGcode::NumeroInvalido(c) => write!(f, "número inválido después de '{c}'"),
            TipoErrorGcode::NumeroBloqueInvalido => write!(f, "número de bloque inválido"),
            TipoErrorGcode::DemasiadasPalabras => write!(f, "más de {MAX_PALABRAS} palabras en la línea"),
            TipoErrorGcode::SubprogramaNoEsta(n) => write!(f, "M98 llama al subprograma O{n}, que no está en el programa"),
            TipoErrorGcode::LlamadaSinNumero => write!(f, "M98 sin el número del subprograma (P)"),
            TipoErrorGcode::SubprogramaSinFin(n) => write!(f, "el subprograma O{n} no termina con M99"),
            TipoErrorGcode::DemasiadasLlamadas => write!(f, "subprogramas llamados unos dentro de otros más de {MAX_LLAMADAS} veces"),
            TipoErrorGcode::VueltaSinLlamada => write!(f, "M99 sin un M98 que lo haya llamado"),
        }
    }
}

/// Lee una línea de texto (sin el salto de línea).
pub fn parsear_linea(texto: &[u8], numero_linea: u32) -> Result<LineaGcode, ErrorGcode> {
    let error = |tipo| ErrorGcode { linea: numero_linea, tipo };
    let mut linea = LineaGcode::vacia(numero_linea);
    let mut i = 0;
    let mut en_comentario = false;

    // `%` al principio (marca de inicio/fin de programa): línea ignorada.
    let primero = texto.iter().position(|c| !c.is_ascii_whitespace());
    if let Some(p) = primero {
        if texto[p] == b'%' {
            return Ok(linea);
        }
    }

    while i < texto.len() {
        let c = texto[i];
        if en_comentario {
            if c == b')' {
                en_comentario = false;
            }
            i += 1;
            continue;
        }
        match c {
            b'(' => {
                en_comentario = true;
                i += 1;
                continue;
            }
            b';' => break,
            c if c.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            c if c.is_ascii_alphabetic() => {}
            _ => {
                // Carácter completo (puede ser UTF-8 de varios bytes) para el mensaje.
                let ch = core::str::from_utf8(&texto[i..]).ok().and_then(|s| s.chars().next()).unwrap_or('?');
                return Err(error(TipoErrorGcode::CaracterInesperado(ch)));
            }
        }
        let letra = c.to_ascii_uppercase();
        i += 1;
        while i < texto.len() && texto[i].is_ascii_whitespace() {
            i += 1;
        }
        let inicio = i;
        if i < texto.len() && (texto[i] == b'+' || texto[i] == b'-') {
            i += 1;
        }
        let mut digitos = false;
        while i < texto.len() && texto[i].is_ascii_digit() {
            i += 1;
            digitos = true;
        }
        if i < texto.len() && texto[i] == b'.' {
            i += 1;
            while i < texto.len() && texto[i].is_ascii_digit() {
                i += 1;
                digitos = true;
            }
        }
        if !digitos {
            return Err(error(TipoErrorGcode::FaltaNumero(letra as char)));
        }
        let valor = Q64::leer(&texto[inicio..i]).ok_or(error(TipoErrorGcode::NumeroInvalido(letra as char)))?;
        if letra == b'N' {
            let entero = valor.piso();
            if valor.es_negativo() || Q64::de_entero(entero) != valor || entero > u32::MAX as i64 {
                return Err(error(TipoErrorGcode::NumeroBloqueInvalido));
            }
            linea.numero_bloque = Some(entero as u32);
        } else {
            linea.agregar(Palabra { letra, valor }).map_err(error)?;
        }
    }
    Ok(linea)
}

/// Recorre un texto G-code línea por línea (acepta `\n` y `\r\n`), devolviendo
/// solo las líneas con contenido. Sin alloc: sirve para archivos enormes.
///
/// **Subprogramas:** un bloque que empieza con `O<n>` y termina con `M99` es un subprograma: el
/// recorrido del programa lo salta, y `M98 P<n> L<veces>` lo recorre `veces` veces (de fábrica
/// una) y vuelve a la línea siguiente al `M98`. Las líneas `M98` y `M99` no se devuelven: quien
/// lee ve las líneas del subprograma como si estuvieran en su lugar, con su número de línea real.
pub struct Lineas<'a> {
    texto: &'a [u8],
    pos: usize,
    numero: u32,
    pila: Llamadas,
}

/// Subprogramas abiertos unos dentro de otros, como mucho.
pub const MAX_LLAMADAS: usize = 8;

/// Un subprograma que se está recorriendo: dónde empieza, cuántas vueltas le quedan y adónde se
/// vuelve.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct Llamada {
    inicio: usize,
    numero_inicio: u32,
    quedan: u32,
    volver: usize,
    numero_volver: u32,
}

/// Los subprogramas abiertos (para retomar un recorrido con [`Lineas::desde_con`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Llamadas {
    abiertas: [Llamada; MAX_LLAMADAS],
    n: u8,
}

impl Llamadas {
    pub const NINGUNA: Llamadas = Llamadas { abiertas: [Llamada { inicio: 0, numero_inicio: 0, quedan: 0, volver: 0, numero_volver: 0 }; MAX_LLAMADAS], n: 0 };
}

impl<'a> Lineas<'a> {
    pub const fn nuevo(texto: &'a [u8]) -> Self {
        Self { texto, pos: 0, numero: 0, pila: Llamadas::NINGUNA }
    }

    /// Retoma un recorrido guardado con `posicion()` y `numero()` (para
    /// procesar un programa de a partes, entre frames, sin guardar referencias
    /// al texto).
    pub const fn desde(texto: &'a [u8], pos: usize, numero: u32) -> Self {
        Self { texto, pos, numero, pila: Llamadas::NINGUNA }
    }

    /// Como [`Lineas::desde`], con los subprogramas que estaban abiertos ([`Lineas::llamadas`]).
    pub const fn desde_con(texto: &'a [u8], pos: usize, numero: u32, pila: Llamadas) -> Self {
        Self { texto, pos, numero, pila }
    }

    /// Los subprogramas abiertos ahora (para guardarlos con `posicion()` y `numero()`).
    pub const fn llamadas(&self) -> Llamadas {
        self.pila
    }

    /// Byte donde empieza la próxima línea a leer.
    pub const fn posicion(&self) -> usize {
        self.pos
    }

    /// Número de la última línea leída.
    pub const fn numero(&self) -> u32 {
        self.numero
    }
}

impl Iterator for Lineas<'_> {
    type Item = Result<LineaGcode, ErrorGcode>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let l = match self.cruda()? {
                Ok(l) => l,
                Err(e) => return Some(Err(e)),
            };
            let error = |tipo| Some(Err(ErrorGcode { linea: l.numero_linea, tipo }));
            let es_m = |m: i64| l.codigos(b'M').any(|v| v == Q64::de_entero(m));
            // La definición de un subprograma: el recorrido la salta entera.
            if let Some(o) = l.valor(b'O') {
                let n = o.redondear().max(0) as u32;
                if !self.saltar_hasta_m99() {
                    return error(TipoErrorGcode::SubprogramaSinFin(n));
                }
                continue;
            }
            if es_m(98) {
                let Some(p) = l.valor(b'P') else { return error(TipoErrorGcode::LlamadaSinNumero) };
                let n = p.redondear().max(0) as u32;
                let veces = l.valor(b'L').map_or(1, |v| v.redondear().max(0) as u32);
                if veces == 0 {
                    continue;
                }
                if self.pila.n as usize >= MAX_LLAMADAS {
                    return error(TipoErrorGcode::DemasiadasLlamadas);
                }
                let Some((inicio, numero_inicio)) = self.buscar(n) else { return error(TipoErrorGcode::SubprogramaNoEsta(n)) };
                self.pila.abiertas[self.pila.n as usize] = Llamada { inicio, numero_inicio, quedan: veces, volver: self.pos, numero_volver: self.numero };
                self.pila.n += 1;
                (self.pos, self.numero) = (inicio, numero_inicio);
                continue;
            }
            if es_m(99) {
                if self.pila.n == 0 {
                    return error(TipoErrorGcode::VueltaSinLlamada);
                }
                let c = &mut self.pila.abiertas[self.pila.n as usize - 1];
                c.quedan -= 1;
                if c.quedan > 0 {
                    (self.pos, self.numero) = (c.inicio, c.numero_inicio);
                } else {
                    (self.pos, self.numero) = (c.volver, c.numero_volver);
                    self.pila.n -= 1;
                }
                continue;
            }
            return Some(Ok(l));
        }
    }
}

impl Lineas<'_> {
    /// La próxima línea con contenido, tal cual (sin seguir subprogramas).
    fn cruda(&mut self) -> Option<Result<LineaGcode, ErrorGcode>> {
        while self.pos < self.texto.len() {
            let resto = &self.texto[self.pos..];
            let fin = resto.iter().position(|&c| c == b'\n').unwrap_or(resto.len());
            let mut cruda = &resto[..fin];
            if cruda.last() == Some(&b'\r') {
                cruda = &cruda[..cruda.len() - 1];
            }
            self.pos += fin + 1;
            self.numero += 1;
            match parsear_linea(cruda, self.numero) {
                Ok(l) if l.esta_vacia() => continue,
                otro => return Some(otro),
            }
        }
        None
    }

    /// Salta hasta pasar el `M99` que cierra el subprograma. `false` si no hay.
    fn saltar_hasta_m99(&mut self) -> bool {
        while let Some(l) = self.cruda() {
            if l.is_ok_and(|l| l.codigos(b'M').any(|v| v == Q64::de_entero(99))) {
                return true;
            }
        }
        false
    }

    /// Dónde empieza el subprograma `O<n>`: la línea siguiente a su cabecera.
    fn buscar(&self, n: u32) -> Option<(usize, u32)> {
        let mut otra = Lineas::nuevo(self.texto);
        while let Some(l) = otra.cruda() {
            if l.is_ok_and(|l| l.valor(b'O').is_some_and(|o| o == Q64::de_entero(n as i64))) {
                return Some((otra.pos, otra.numero));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(t: &str) -> Q64 {
        Q64::leer(t.as_bytes()).unwrap()
    }

    #[test]
    fn lee_palabras_y_comentarios() {
        let l = parsear_linea(b"N10 g1 X-1.5 y +2 (comentario) Z.25 ; resto", 3).unwrap();
        assert_eq!(l.numero_bloque, Some(10));
        assert_eq!(l.numero_linea, 3);
        assert_eq!(l.valor(b'G'), Some(Q64::UNO));
        assert_eq!(l.valor(b'x'), Some(q("-1.5")));
        assert_eq!(l.valor(b'Y'), Some(Q64::de_entero(2)));
        assert_eq!(l.valor(b'Z'), Some(q("0.25")));
        assert!(l.tiene_coordenadas());
        assert_eq!(l.palabras().len(), 4);
    }

    #[test]
    fn varios_codigos_en_un_bloque() {
        let l = parsear_linea(b"G90 G17 G0 X1", 1).unwrap();
        let g: [Q64; 3] = [Q64::de_entero(90), Q64::de_entero(17), Q64::CERO];
        assert!(l.codigos(b'G').eq(g.into_iter()));
        assert_eq!(parsear_linea(b"G90.1", 1).unwrap().valor(b'G'), Some(q("90.1")));
    }

    #[test]
    fn errores_con_linea() {
        let e = parsear_linea(b"G1 X", 7).unwrap_err();
        assert_eq!(e, ErrorGcode { linea: 7, tipo: TipoErrorGcode::FaltaNumero('X') });
        assert_eq!(parsear_linea(b"G1 #5", 1).unwrap_err().tipo, TipoErrorGcode::CaracterInesperado('#'));
        assert_eq!(parsear_linea(b"G1 X\xc3\xb1", 1).unwrap_err().tipo, TipoErrorGcode::FaltaNumero('X'));
        assert_eq!(parsear_linea(b"N1.5 G0", 1).unwrap_err().tipo, TipoErrorGcode::NumeroBloqueInvalido);
        assert_eq!(parsear_linea(b"N-1 G0", 1).unwrap_err().tipo, TipoErrorGcode::NumeroBloqueInvalido);
        extern crate std;
        assert_eq!(std::format!("{e}"), "línea 7: falta número después de 'X'");
    }

    extern crate std;

    /// Las X de las líneas que entrega el recorrido.
    fn xs(texto: &[u8]) -> Result<std::vec::Vec<i64>, ErrorGcode> {
        Lineas::nuevo(texto).filter_map(|l| l.map(|l| l.valor(b'X').map(|x| x.redondear())).transpose()).collect()
    }

    /// M98 recorre el subprograma las veces que dice L y vuelve; la definición no se recorre sola.
    #[test]
    fn los_subprogramas_se_llaman_y_vuelven() {
        let t = b"G0 X1\nM98 P100 L2\nG0 X9\nM30\nO100\nG1 X5\nG1 X6\nM99\n";
        assert_eq!(xs(t).unwrap(), [1, 5, 6, 5, 6, 9]);
        // La definición antes del programa: se salta igual. Sin L, una vez.
        let t = b"O7\nG1 X5\nM99\nG0 X1\nM98 P7\nG0 X9\n";
        assert_eq!(xs(t).unwrap(), [1, 5, 9]);
        // Uno dentro de otro.
        let t = b"M98 P1 L2\nM30\nO1\nG1 X1\nM98 P2 L3\nM99\nO2\nG1 X2\nM99\n";
        assert_eq!(xs(t).unwrap(), [1, 2, 2, 2, 1, 2, 2, 2]);
        // Las líneas del subprograma llevan su número real (para marcarlas en el editor).
        let t = b"M98 P5\nO5\nG1 X3\nM99\n";
        let l: std::vec::Vec<u32> = Lineas::nuevo(t).map(|l| l.unwrap().numero_linea).collect();
        assert_eq!(l, [3]);
    }

    /// Lo que no se puede, con su motivo.
    #[test]
    fn los_subprogramas_que_fallan() {
        let tipo = |t: &[u8]| xs(t).unwrap_err().tipo;
        assert_eq!(tipo(b"M98 P3\n"), TipoErrorGcode::SubprogramaNoEsta(3));
        assert_eq!(tipo(b"M98\n"), TipoErrorGcode::LlamadaSinNumero);
        assert_eq!(tipo(b"G0 X1\nO4\nG1 X2\n"), TipoErrorGcode::SubprogramaSinFin(4));
        assert_eq!(tipo(b"M99\n"), TipoErrorGcode::VueltaSinLlamada);
        assert_eq!(tipo(b"M98 P1\nO1\nM98 P1\nM99\n"), TipoErrorGcode::DemasiadasLlamadas);
        let e = xs(b"G0 X1\nM98 P3\n").unwrap_err();
        assert_eq!(std::format!("{e}"), "línea 2: M98 llama al subprograma O3, que no está en el programa");
    }

    /// Retomar a mitad de un subprograma, con sus llamadas guardadas.
    #[test]
    fn retomar_dentro_de_un_subprograma() {
        let t = b"M98 P1 L2\nG0 X9\nM30\nO1\nG1 X1\nG1 X2\nM99\n";
        let mut l = Lineas::nuevo(t);
        l.next();
        let (pos, num, pila) = (l.posicion(), l.numero(), l.llamadas());
        let resto: std::vec::Vec<i64> = Lineas::desde_con(t, pos, num, pila).map(|l| l.unwrap().valor(b'X').unwrap().redondear()).take(4).collect();
        assert_eq!(resto, [2, 1, 2, 9]);
    }

    #[test]
    fn retomar_un_recorrido() {
        let texto = b"G0 X1\nG1 X2\nG1 X3\n";
        let mut l = Lineas::nuevo(texto);
        l.next();
        let (pos, num) = (l.posicion(), l.numero());
        let mut otra = Lineas::desde(texto, pos, num);
        assert_eq!(otra.next().unwrap().unwrap().numero_linea, 2);
        assert_eq!(otra.next().unwrap().unwrap().valor(b'X'), Some(Q64::de_entero(3)));
        assert!(otra.next().is_none());
    }

    #[test]
    fn recorre_texto_saltando_vacias() {
        let texto = b"%\r\n(cabecera)\r\nG21\r\n\r\n  ; nada\nG0 X1\nG1 X2 F100";
        let lineas: [u32; 3] = [3, 6, 7];
        let leidas = Lineas::nuevo(texto).map(|l| l.unwrap().numero_linea);
        assert!(leidas.eq(lineas.into_iter()));
    }
}
