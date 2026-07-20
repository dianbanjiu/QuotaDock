# QuotaDock

[English](README.md) | [简体中文](README.zh-CN.md)

QuotaDock is a Rust + Slint Windows tray application for subscription traffic monitoring.

## Current Scope

The current implementation provides:

- Rust 2024 Cargo project.
- Slint main window and `SystemTrayIcon`.
- Tray menu status for the current account, remaining traffic, estimated reset date, refresh, overview, settings, pause/resume, startup, and exit.
- Preset tray icons for normal, warning, critical, and error states.
- Window close requests hide to tray by default; disabling `Close to tray` makes the close button exit the application.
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
- Presentation-layer account-card ViewModels and settings state mapping, keeping domain types out of Slint.
- Centralized traffic byte and ratio formatting for decimal GB and binary GiB display.
- Compact top toolbar navigation with overview, settings, refresh-all, and add-account actions, plus full-width 92px single-row account cards with a 46px provider logo, adjacent identity and status, remaining/total traffic, update time, and right-aligned actions.
- Bundled SVG action icons use fixed centered containers instead of font baselines; a window-level delayed tooltip overlay keeps action hints and full account timestamps visible outside card and scroll clipping boundaries.
- Account details retain left-aligned traffic progress with bounded ratios, explicit used/remaining text, and distinct unknown and over-quota states.
- Compact account details page with explicit traffic totals and percentages, reset and last-success metadata, recent-error display, refresh/edit/delete actions, and a lightweight history placeholder.
- Provider-aware standalone account editor for adding and editing Just My Socks accounts, testing unsaved connection data, validating fields, deleting saved accounts, and confirming discarded changes.
- Multi-account cards with per-account refresh, details, edit, connection test, enable/disable, and confirmed deletion actions.
- Transactional account persistence keeps query URLs in Credential Manager and removes an account's credential, cache, and refresh schedule on deletion.
- Automatic migration from the legacy single-account configuration shape to the versioned account array, preserving the credential key.
- Grouped Settings cards use compact, vertically centered controls and retain descriptions only for contextual defaults and alert thresholds; changes apply immediately, save failures appear in the page header, and successful saves do not leave persistent status text.
- Centralized Simplified Chinese (`zh-CN`), Traditional Chinese (`zh-TW`), and English (`en`) translations with immediate window, tray, status, validation, and notification updates; configuration stores only the locale code and unknown locales fall back to English.
- Responsive layouts support a 760×500 minimum window, elide long account and status text, retain scrolling only when content overflows, and expose keyboard-focusable top navigation and actions in the normal Tab order.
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

## Packaging

Release builds embed the Windows application icon and version metadata from `resources/windows/app.rc`.

Build the installer after a release build:

```powershell
cargo build --release
iscc.exe installer\setup.iss
```

The installer is written to `target/installer/QuotaDockSetup-0.1.0.exe`. It installs for the current user under `%LOCALAPPDATA%\Programs\QuotaDock`, creates a Start Menu shortcut, and offers an optional current-user startup task using `--background`.

Uninstall removes program files and the startup registry value. User configuration, cache, logs, and Windows Credential Manager entries are retained by default; the uninstaller asks before deleting `%APPDATA%\QuotaTray`, `%LOCALAPPDATA%\QuotaTray`, and stored account credentials.

## Usage

1. Launch QuotaDock from the Start Menu or `target\release\quota-dock.exe`.
2. Select Add Account on the Overview page.
3. Enter an account name and the Just My Socks traffic query URL.
4. Use Test Connection to validate the URL, then Save.
5. Use Refresh Now from the window or tray menu for a manual refresh.

The window close button hides to tray while `Close to tray` is enabled. Disable it to make the close button exit, or use Exit from the tray menu; both exit paths stop the scheduler and release the single-instance guard.

## Privacy

QuotaDock stores the Just My Socks query URL in Windows Credential Manager. `config.json` stores only the credential key, account metadata, and non-sensitive preferences. Cache files store traffic snapshots and alert counters, not the query URL.

Logs must not contain full query URLs, tokens, cookies, or raw provider responses. Provider logs are limited to host-level request context and sanitized errors.

## Troubleshooting

- If the app does not start, run `target\release\quota-dock.exe` from PowerShell and check `%LOCALAPPDATA%\QuotaTray\logs`.
- If traffic is stale, use Refresh Now and verify the query URL with Test from the account actions or editor.
- If startup does not work, toggle Start with Windows off and on; QuotaDock rewrites `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\QuotaDock` with the current executable path.
- If a moved installation still starts the old path, launch the new executable once and enable Start with Windows again.
- If a second launch does not show the existing window, exit QuotaDock from the tray and start it again.

## Architecture

The dependency direction is:

```text
Slint UI -> Presentation -> Services -> Domain -> Providers / Infrastructure
```

UI callbacks only issue presentation commands. HTTP, config, cache, credentials, notifications, registry access, and single-instance IPC stay out of Slint files. Provider implementations convert provider-specific responses into `TrafficSnapshot` before data reaches services or UI mapping.

## Provider Extension

To add another provider:

1. Add a `ProviderKind` variant and credential shape in `src/domain/provider.rs`.
2. Implement `SubscriptionProvider` in `src/providers/`.
3. Register the provider in `src/providers/registry.rs` or the service construction path.
4. Add provider-specific tests for HTTP status handling, response validation, sensitive logging, and traffic math.
5. Extend the account editor through presentation/service state and a provider-specific form, never by making UI call provider or infrastructure code directly.

## Release Measurements

Measured on Windows on 2026-07-19 using `target\release\quota-dock.exe` with temporary `APPDATA` and `LOCALAPPDATA`, no configured account:

- Executable size: 11,901,440 bytes.
- Installer size: 6,955,607 bytes.
- Idle CPU over a 5 second sample after a 5 second warm-up: 0.000% of one core.
- Working set: 99.97 MB.
- Private memory: 90.12 MB.
- Threads: 23.
- Handles: 308.
- TCP connections after the 10 second idle sample: 0.
- Runtime files written during startup sample: `config.json` only; no file changed during the measured 5 second idle interval.

The memory result is above the initial 30 MB engineering target. The current measurement points to the GUI/runtime baseline rather than refresh scheduling or network activity; no high-frequency polling, idle network request, or continuous idle disk write was observed. The layout matrix covers 760px, 950px, and 1200px widths; Simplified Chinese, Traditional Chinese, and English; light and dark themes; and empty, single-account, and multi-account states. Window-open latency, manual refresh resource deltas, and long-running tray stability require interactive validation with a real account.
