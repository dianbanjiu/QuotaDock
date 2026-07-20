# QuotaDock

[English](README.md) | [简体中文](README.zh-CN.md)

QuotaDock is a lightweight Windows tray application for monitoring subscription traffic.

The current version supports Just My Socks and runs on Windows.

## Features

- Monitor multiple subscription accounts from one window.
- View remaining, used, and total traffic with the estimated reset date.
- Refresh one account or all accounts manually, or use scheduled refresh.
- Receive notifications for low traffic and repeated refresh failures.
- Keep the application in the system tray and optionally start it with Windows.
- Switch between light, dark, and system themes.
- Use Simplified Chinese, Traditional Chinese, or English.
- Store traffic query URLs securely in Windows Credential Manager.

## Requirements

- 64-bit Windows.
- A Just My Socks traffic query URL.

## Build from Source

Install Rust stable and the Visual C++ Build Tools, then run:

```powershell
cargo build --release
```

The executable is written to `target\release\quota-dock.exe`.

To create the Windows installer after building the release executable:

```powershell
iscc.exe installer\setup.iss
```

Pushing a version tag that matches `Cargo.toml`, such as `v0.1.0`, creates a GitHub Release containing the versioned installer and its SHA-256 checksum.

## Usage

1. Start QuotaDock.
2. Select **Add Account** on the Overview page.
3. Enter an account name and the Just My Socks traffic query URL.
4. Select **Test Connection**, then save the account.
5. Use the window or tray menu to refresh traffic data.

Closing the window hides it in the system tray by default. Use **Exit** from the tray menu to close the application completely.

## Privacy

QuotaDock stores traffic query URLs in Windows Credential Manager. Configuration and cache files do not contain query URLs.

Logs are designed to exclude full query URLs, tokens, cookies, and raw provider responses.

## Troubleshooting

- If the application does not start, run `target\release\quota-dock.exe` from PowerShell and check `%LOCALAPPDATA%\QuotaTray\logs`.
- If traffic data is stale, use **Refresh Now** and test the query URL from the account editor.
- If startup stops working after moving the application, disable and re-enable **Start with Windows**.
- If a second launch does not show the existing window, exit QuotaDock from the tray and start it again.
