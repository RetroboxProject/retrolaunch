mod app;
#[cfg(debug_assertions)]
mod devhook;
mod geom;
mod gfx;
mod input;
mod launcher;
mod svg;
mod ui;
mod viewer;

fn main() {
    if let Err(e) = app::run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
