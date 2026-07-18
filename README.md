# QuotaDock

QuotaDock is a Rust + Slint Windows tray application for subscription traffic monitoring.

## Current Scope

Phase 1 provides the application skeleton:

- Rust 2024 Cargo project.
- Slint main window and `SystemTrayIcon`.
- Tray menu actions for opening, hiding, and exiting.
- Window close requests hide the window instead of ending the process.
- Windows named Mutex based single-instance guard.
- Basic `tracing` initialization.
- Layered source directory skeleton.

Provider integration, configuration, refresh scheduling, caching, and alerts are intentionally left for later phases.

## Build

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all
cargo build --release
```

On Windows MSVC targets, Visual C++ Build Tools must provide `link.exe`. On GNU targets, MinGW Windows import libraries must be available to the linker.
