# QuotaDock

QuotaDock is a Rust + Slint Windows tray application for subscription traffic monitoring.

## Current Scope

The current implementation provides:

- Rust 2024 Cargo project.
- Slint main window and `SystemTrayIcon`.
- Tray menu status for the current account, remaining traffic, estimated reset date, refresh, overview, settings, pause/resume, startup, and exit.
- Preset tray icons for normal, warning, critical, and error states.
- Window close requests hide the window instead of ending the process.
- Windows named Mutex based single-instance guard with lightweight named-event activation of the primary window.
- Basic `tracing` initialization.
- Layered source directory skeleton.
- UI-independent domain models for accounts, providers, query states, and traffic snapshots.
- Provider registry and `SubscriptionProvider` abstraction.
- Just My Socks traffic fetching with URL validation, response size limits, safe traffic math, and host-only logging.
- Estimated reset date calculation using the local timezone.
- JSON configuration storage under `%APPDATA%/QuotaTray/config.json`.
- JSON cache storage under `%LOCALAPPDATA%/QuotaTray/cache.json`.
- File logging support under `%LOCALAPPDATA%/QuotaTray/logs/`.
- Atomic config/cache writes with temporary files and `.bak` backups.
- Configuration defaults, versioning, and migration framework.
- Windows Credential Manager backed query URL storage behind a `CredentialStore` abstraction.
- Presentation-layer application state and ViewModel mapping for overview and settings screens.
- Centralized traffic byte and ratio formatting for decimal GB and binary GiB display.
- Overview screen fields for account, provider, traffic totals, ratios, reset estimate, last success time, query state, and manual refresh.
- Settings screen for account metadata, Just My Socks query URL entry, connection testing, refresh/display/startup/window/notification preferences, and URL show/hide behavior.
- Manual refresh and connection-test commands that synchronize background results to Slint with `invoke_from_event_loop`.
- Single-threaded Tokio refresh scheduler with command-driven manual refresh, automatic refresh, pause/resume, settings reload, and shutdown.
- Refresh deduplication per account, with cached snapshots preserved after failed refreshes.
- Alert handling for low, critical, and exhausted traffic states with persisted duplicate-notification suppression.
- Consecutive refresh-failure notifications that reset after the next successful refresh.
- Traffic reset detection based on a large used-traffic drop near the expected reset date, with old alert state cleared for the new cycle.
- Windows toast notification integration with redacted failure logging.
- Current-user Windows startup integration using `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` with the `--background` argument.
- Startup registry reconciliation rewrites the current executable path when the program has moved.

## Build

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all
cargo build --release
```

On Windows MSVC targets, Visual C++ Build Tools must provide `link.exe`. On GNU targets, MinGW Windows import libraries must be available to the linker.
