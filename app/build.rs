fn main() {
    // El icono va dentro del exe, y de él salen el de la ventana y el de la bandeja: si cambia, hay que volver a meterlo.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
