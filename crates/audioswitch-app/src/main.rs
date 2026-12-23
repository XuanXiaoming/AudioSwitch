// Prevents an extra console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core_app;
mod osd;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let autostart_launch = args.iter().any(|a| a == "--autostart");
    let code = core_app::run(autostart_launch);
    std::process::exit(code);
}
