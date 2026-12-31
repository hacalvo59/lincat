# RustGraph: normas de diseño

RustGraph es una librería para hacer interfaces, no una app. Las apps (CAM, CNC, CAD…) son proyectos aparte que usan solo RustGraph.
El código y los comentarios van en castellano.

La receta de fondo de la que salen estas normas está en `LA-NORMA.md` (objetos de 7
matrices, ids, funciones finitas, calcular o correr bits, bus, G-code).

## 1. Memoria: sin alloc, sin libc

- Nada fuera de los tests usa `alloc`: ni `Vec`, `Box`, `String`, `vec!`,
  `format!` ni `extern crate alloc`. Los tests sí pueden usar std.
- Sin libc y sin crates externos. Lo que haga falta se escribe en Rust a la
  medida del problema; no se traduce libc ni se escribe un malloc.
- Cada pieza declara su máximo con constantes y, al llegar al tope, lo dice
  (`Result` o `false`). Nunca se queda callada.
- Lo chico y acotado va en arreglos fijos dentro de la estructura
  (como `RegistroObjetos`, `Ring<T, N>`, `Arbol<N>`).
- Lo grande, o lo que depende del tamaño de la pantalla, lo da quien llama:
  `&'a mut [T]` más una función `bytes_memoria(...)`; `main` lo pide con
  `mmap`. Nunca arreglos enormes dentro de una estructura, nunca `Copy` en
  estructuras grandes.
- Se referencia por número (`u8`, `u16`), no con `Box` ni punteros.

## 2. Números: todo Q64.64

- **Un solo tipo:** Q64.64 en `i128` (`motor::q64`) para todo lo que se guarda,
  viaja o se compara: geometría, CAM, capa 0, cámara, compositor, bus.
  Aritmética entera: el mismo resultado bit a bit en cualquier máquina.
  Decidido el 2026-12-06; el 2026-12-12 se borró `motor::q32` (ya no queda
  nada en Q32). Producto ≈5 ns, división ≈43 ns, raíz ≈111 ns: en los bucles
  por píxel se calcula lo fijo una vez por cuadro y se suma, no se divide.
- No hay dos formatos con conversiones: cada conversión redondea y rompe el
  determinismo. Q16.16 solo podría vivir como detalle local de un bucle por
  píxel si una medición lo justifica; nunca en un tipo público ni en el bus.
- Hecho (2026-12-12): la capa 0 (`objeto::Transformacion`: centro, z,
  `q64::Cuaternion`, escala), la cámara y el `Afin` del compositor están en
  Q64. El bucle por píxel del compositor recorre en Q64 exacto (una
  multiplicación por fila, sumas i128 por píxel).
- Excepción documentada: el dibujo por píxel de un objeto en `escritorio/escritorio/src/objeto.rs`
  arma coeficientes Q16.16 locales en un solo lugar (`Transformacion::rotacion_q16`,
  `escala_q16`) y los usan solo sus bucles por píxel: `dibujar_rigido` (la ventana girada),
  `rasterizar` (la capa a su densidad), `pintar_partes` (las celdas y el marco a escala),
  `inversa_local`, `sdf16_local` (el borde redondeado) y `px_marco` (medidas del marco). No se
  guardan, no viajan por el bus ni salen del objeto.
- Hecho (2026-11-30): `engine`, la geometría Q16 del motor y los archivos
  sueltos de `cam` pasaron a `temporal/`, que el 2026-12-06 salió del proyecto a `proyecto/consulta_lincat/raiz_rustgraph/temporal/`. No
  hace falta un motor geométrico: la forma la arman las capas de
  `modulos/tensor` (con la biblioteca `modulos/funcion-mat` y la tabla `modulos/tabla`).
- El paso de milímetros a píxeles se hace en un solo lugar: al proyectar.

## 3. Bus: registros de tamaño fijo

- Como los registros de COBOL: todos los paquetes miden lo mismo, lleven
  mucha o poca información. Esa es su fuerza. El bus es un clon adaptado de
  EtherCAT y es el centro de todo.
- Registro (`bus/bus/src/evento_registro.rs`): **cabecera de 32 bits** (control, tipo,
  entidad 7 bits, matriz 3 bits, casilla 5 bits, formato, jerarquía, flags 8 bits)
  **+ byte de control (7 señales + 1: «sigue otro paquete de la tanda») + dato de 128
  bits**. Desde el 2026-12-12 viaja en `Evento::Registro { cab, control, dato }`, en una
  casilla de 32 bytes igual para todo evento (comprobado en compilación): un Q64 entero va
  en un paquete y un ciclo.
- Formato del dato: entero, Q64, bits (máscara de capas). Los avisos de capa
  llevan su bit en el dato: varios se pueden sumar con OR sin perder nada.
- La jerarquía (0 = la más urgente) es para el planificador del bus.
- El bus lleva avisos y valores chicos; lo grande (puntos, listas) va por
  referencia a la memoria del objeto.
- Ids de RustGraph: clave = catálogo + número, todos en `rustgraph/catalogo` (el único
  lugar donde se definen; desde el 2026-12-19). El tensor del CAM tiene su propia tabla
  (`modulos/tabla`): misma filosofía, cosas distintas; no se mezclan. Cómo se atiende cada capa (orden, ciclo, z):
  `escritorio/escritorio/src/tabla_ids.rs`. Byte de activación por widget: 7 señales + 1 de control.
- **Planificador (hecho el 2026-12-12, `bus/bus/src/{buzones,planificador}.rs`):** un
  buzón (anillo) por jerarquía que retiene lo no consumido y dice cuando está lleno; un
  trabajador fijo por núcleo (hilos sin libc: `kernel::hilo`); las jerarquías 0-2
  (críticas) en los núcleos rápidos enteros, sin dormir y pidiendo tiempo real; las 3-7
  en los eficientes, durmiendo en un futex hasta que se publica (`kernel::nucleos`).
  Hecho (2026-12-13): el ciclo T con el reloj invariante (`kernel::reloj`: TSC calibrado;
  `bus::ciclo`: vueltas de período fijo sin acumular atraso) y varios productores (un anillo
  por productor y jerarquía; el corte de cada vuelta atiende en orden fijo y sin partir
  tandas). Falta el permiso de tiempo real (`cap_sys_nice`) que da el usuario.

## 4. Objetos: capas, como en GIMP o Photoshop

Idea tomada del trabajo con capas de GIMP y Photoshop y
llevada a los widgets (no hay Wayland ni Mutter):

- Todo widget, la ventana incluida, es un bloque de matrices fijas apiladas
  como un cubo. Cada matriz tiene una sola responsabilidad: transformación
  (4×4), contenido, sombra, brillo, borde… El orden lo da z.
- Cada matriz tiene su flag de activación (el «ojo» de la capa). Un widget
  enciende solo las que necesita.
- **La ventana es el primer objeto, el contenedor:** agrupa a los objetos que
  se le agregan, ignora lo que tiene encima, ningún objeto escribe en ella, y
  una vez mostrada no se vuelve a dibujar (salvo que cambie ella misma: tamaño
  o tema). Es la más grande y se paga una sola vez.
- Los objetos de encima flotan en su propia capa. El contenido se dibuja una
  vez; rotar, mover o escalar cambia solo su matriz de transformación. Ningún
  otro objeto se entera ni se redibuja.
- Se redibuja una capa solo cuando cambia su contenido o se agranda mucho
  (para no pixelar). Lo que cambia seguido dentro de una ventana (texto de un
  editor, listas, números) va como objeto propio encima, no en la ventana.
- Juntar las capas para el monitor es lo mínimo: por los planos de la placa
  de video (DRM) cuando los hay, o mezclando solo la zona chica del objeto
  que cambió. Nunca se recalcula la ventana.
- Las matrices grandes se arman con bloques iguales (p. ej. 64×64) repartidos
  desde la reserva de `main`: tamaño fijo sin desperdicio. Una capa apagada
  no ocupa bloques.

## 5. CNC y diseño, mismo widget

- **CNC:** que cumpla, siempre igual. Se encienden transformación, contenido y
  sombra; tiempo por cuadro mínimo y constante (tema determinista). La sombra va
  porque el relieve de los botones ayuda a ver qué se aprieta en el taller y cuesta
  poco: la superficie es chica, cada capa se dibuja una vez y da el mismo resultado
  siempre (decidido el 2026-12-31). Las demás capas de efecto quedan apagadas.
- **Diseño:** lo visual importa; se encienden las capas de efecto.
- El código y el bus no cambian: solo los flags (parte del tema).

## 6. Compositor (`escritorio/compositor`)

- Recibe de `main` la capa de la ventana (ancho × alto) y una reserva de
  bloques de `PX_BLOQUE` píxeles; cada capa de un widget toma bloques seguidos.
- Cada capa guarda color premultiplicado + opacidad: el widget se dibuja una
  vez sobre negro y otra sobre blanco (así sirven todas las primitivas).
- `componer(zona)`: copia la ventana y pone encima los widgets por z, con su
  transformación (Q64 exacto, bilineal). Por zonas da lo mismo que todo.
- Avisos del bus: transformación → solo arma la zona; otra matriz → redibuja
  esa capa cuando le toca por su ciclo (`aviso` + `atender_pendientes`).
- `ObjetoUniversal` implementa `Widget`: `activas()` (7 + 1), `encender`,
  `rasterizar(matriz, ...)`. El demo lo usa (ventanas A, B, C).

## 7. Pendiente

- Hecho (2026-12-13): una capa que se ve a más de 1,5× su densidad (o a menos de la
  mitad) se redibuja a su escala por su ciclo (`compositor`: densidad por capa, de a 1/4,
  entre 1/4 y 8; sin bloques, la mitad hasta 1).
- Hecho (2026-12-13): contenido de cualquier tamaño: láminas de ancho × alto celdas en la
  reserva de contenido (`escritorio::contenido`, bloques de 64×64 que da `main`); el
  escritorio la guarda y el compositor compone `ConContenido` (objeto + reserva).
- Hecho (2026-12-13): planos de la placa (`display::planos`: listar, tomar por número,
  mostrar/escalar, soltar; `compositor`: `aplanar`, `poner_en_plano`, sin daño al moverlo).
  El demo: P sube la ventana activa (girada vuelve a la pantalla). Falta probarlo en la
  pantalla real (Ctrl+Alt+F3); esta placa tiene 16 planos con ARGB.

## Verificación

Antes de commitear: `cargo test`, y en los binarios
`nm <binario> | grep __rust_alloc` (debe dar vacío) y `readelf -d` sin NEEDED.
