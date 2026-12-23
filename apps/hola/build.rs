// Binario sin libc: nada de crt1.o ni libc; _start lo pone rt.
fn main() {
    println!("cargo:rustc-link-arg-bins=-nostartfiles");
    println!("cargo:rustc-link-arg-bins=-nostdlib");
    println!("cargo:rustc-link-arg-bins=-static");
    // Con panic=abort no hay unwinding, pero core precompilado referencia el símbolo.
    println!("cargo:rustc-link-arg-bins=-Wl,--defsym,rust_eh_personality=0");
}
