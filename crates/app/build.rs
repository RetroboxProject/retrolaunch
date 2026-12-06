//! The ScreenScraper developer login is compiled in, as in EmulationStation.
fn main() {
    println!("cargo:rerun-if-env-changed=RETROLAUNCH_SCREENSCRAPER_DEV");
    println!("cargo:rerun-if-env-changed=RETROLAUNCH_SCREENSCRAPER_SOFTNAME");
}
