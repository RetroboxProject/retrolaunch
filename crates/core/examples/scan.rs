//! `cargo run -p retrolaunch-core --example scan -- <roms_dir>`: resumen del escaneo.
fn main() {
    let dir = std::env::args().nth(1).expect("uso: scan <roms_dir>");
    let t = std::time::Instant::now();
    let systems = retrolaunch_core::scan_roms(std::path::Path::new(&dir)).expect("no se pudo leer");
    let total: usize = systems.iter().map(|s| s.games.len()).sum();
    for s in systems.iter().filter(|s| !s.games.is_empty()) {
        println!("{:<18} {:<8} {:>6} juegos{}", s.id, if s.def.is_some() { "conocido" } else { "?" }, s.games.len(),
            if s.games.iter().any(|g| g.meta.is_some()) { "  [gamelist]" } else { "" });
    }
    println!("{} sistemas, {total} juegos, {:?}", systems.len(), t.elapsed());
}
