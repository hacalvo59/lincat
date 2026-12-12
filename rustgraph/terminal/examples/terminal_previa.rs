//! Una terminal de verdad, dibujada en un PNG: lanza una orden en una pty (con `kernel`), le
//! pasa a la terminal de RustGraph lo que el programa escribe y guarda la imagen.
//!
//!     cargo run -p rustgraph-terminal --example terminal_previa -- salida.png ["orden"] [oscuro|claro]

use kernel::proceso::{esperar, Pty};
use motor::Rect;
use rustgraph_aspecto::Paleta;
use rustgraph_render::Surface;
use rustgraph_terminal::{celdas_memoria, medida_para, Terminal, CELDA_VACIA};
use rustgraph_texto::Fuente;

const ORDEN: &str = "printf '\\033[1mRustGraph\\033[0m: una terminal propia\\n\\n'; \
for i in 0 1 2 3 4 5 6 7; do printf \"\\033[4${i}m  \\033[0m\"; done; echo; \
for i in 0 1 2 3 4 5 6 7; do printf \"\\033[10${i}m  \\033[0m\"; done; echo; echo; \
printf '\\033[31mrojo \\033[32mverde \\033[33mamarillo \\033[34mazul \\033[35mmagenta \\033[36mcian\\033[0m\\n'; \
printf '\\033[38;2;255;140;0mnaranja de 24 bits\\033[0m  \\033[7m inverso \\033[0m  \\033[4msubrayado\\033[0m\\n\\n'; \
echo '$ ls /'; ls --color=always /; echo; echo '$ stty size'; stty size";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let salida = args.get(1).map(String::as_str).unwrap_or("terminal.png");
    let orden = args.get(2).map(String::as_str).unwrap_or(ORDEN);
    let paleta = if args.get(3).map(String::as_str) == Some("claro") { Paleta::clara() } else { Paleta::oscura() };

    let (w, h) = (1000u32, 560u32);
    let area = Rect::new(0, 0, w, h);
    let fuente = Fuente::MONO;
    let (cols, filas) = medida_para(area, &fuente);
    let mut memoria = vec![CELDA_VACIA; celdas_memoria(cols, filas, 500)];
    let mut t = Terminal::nueva(&mut memoria, cols, filas).unwrap();
    t.foco = true;

    let pty = Pty::abrir(filas, cols).expect("no se pudo abrir /dev/ptmx");
    let orden_c = format!("{orden}\0");
    let argv = [b"/bin/sh\0".as_ptr(), b"-c\0".as_ptr(), orden_c.as_ptr(), std::ptr::null()];
    let envp = [b"TERM=xterm-256color\0".as_ptr(), b"PATH=/usr/bin:/bin\0".as_ptr(), b"LANG=C.UTF-8\0".as_ptr(), std::ptr::null()];
    // SAFETY: cadenas terminadas en 0 y listas terminadas en nulo, vivas hasta lanzar.
    let pid = unsafe { pty.lanzar(b"/bin/sh\0", &argv, envp.as_ptr()) }.expect("no se pudo lanzar /bin/sh");
    let mut b = [0u8; 4096];
    loop {
        match kernel::read(pty.maestro, &mut b) {
            Ok(0) | Err(_) => break, // EIO: el programa terminó
            Ok(n) => t.recibir(&b[..n]),
        }
    }
    let fin = esperar(pid, false);
    pty.cerrar();

    let mut px = vec![0u32; (w * h) as usize];
    // SAFETY: `px` vive hasta el final y mide w × h.
    let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
    t.dibujar(&s, &paleta, area, &fuente);
    rustgraph_png::guardar_surface_png(salida, &s).unwrap();
    println!("{cols}×{filas}, {fin:?}, guardado en {salida}");
}
