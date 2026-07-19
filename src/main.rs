#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    if let Err(error) = quota_dock::app::run() {
        eprintln!("QuotaDock failed to start: {error}");
        std::process::exit(1);
    }
}
