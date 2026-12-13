//! Prueba con root: qué dispositivos son teclados y si se pueden tomar en exclusiva (y que se
//! sueltan al cerrar). Toma el teclado apenas un instante.
//!
//!     sudo ./target/release/examples/probar_teclados

fn main() {
    let mut n_teclados = 0;
    for i in 0..input::MAX_DISPOSITIVOS {
        let ruta = std::format!("/dev/input/event{i}\0");
        let Ok(inp) = input::Input::open(ruta.as_bytes()) else { continue };
        let nombre = std::fs::read_to_string(std::format!("/sys/class/input/event{i}/device/name")).unwrap_or_default();
        let teclado = inp.es_teclado();
        let tomado = teclado && inp.tomar_exclusivo().is_ok();
        // Otra vez: si ya está tomado por este mismo programa, el kernel dice EBUSY.
        let ocupado = tomado && inp.tomar_exclusivo().is_err();
        println!("event{i:<2} {:<40} teclado: {teclado:<5} tomado: {tomado:<5} ocupado después: {ocupado}", nombre.trim());
        n_teclados += teclado as usize;
        drop(inp); // al cerrar, el kernel lo suelta
        if teclado {
            let otra = input::Input::open(ruta.as_bytes()).unwrap();
            assert!(otra.tomar_exclusivo().is_ok(), "al cerrar se soltó");
        }
    }
    println!("teclados: {n_teclados}");
}
