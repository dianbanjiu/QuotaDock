#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod domain;
mod error;
mod infrastructure;
mod presentation;
mod providers;
mod services;

fn main() {
    if let Err(error) = app::run() {
        eprintln!("QuotaDock failed to start: {error}");
        std::process::exit(1);
    }
}
