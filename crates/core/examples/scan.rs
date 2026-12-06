//! `cargo run -p retrolaunch-core --example scan -- <roms_dir>`: scan summary.
fn main() {
    let dir = std::env::args().nth(1).expect("usage: scan <roms_dir>");
    let t = std::time::Instant::now();
    let systems = retrolaunch_core::scan_roms(std::path::Path::new(&dir), &retrolaunch_core::systems::SystemCatalog::builtin()).expect("could not read the directory");
    let total: usize = systems.iter().map(|s| s.games.len()).sum();
    for s in systems.iter().filter(|s| !s.games.is_empty()) {
        println!("{:<18} {:<8} {:>6} games{}", s.id, if s.def.is_some() { "known" } else { "?" }, s.games.len(),
            if s.games.iter().any(|g| g.meta.is_some()) { "  [gamelist]" } else { "" });
    }
    println!("{} systems, {total} games, {:?}", systems.len(), t.elapsed());
}
