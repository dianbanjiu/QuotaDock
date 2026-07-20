# QuotaDock

[English](README.md) | [简体中文](README.zh-CN.md)

QuotaDock 是一款用于监控订阅流量的轻量级 Windows 托盘应用。

当前版本支持 Just My Socks，并仅在 Windows 上运行。

## 主要功能

- 在一个窗口中管理和监控多个订阅账号。
- 查看剩余、已用和总流量，以及预计重置日期。
- 手动刷新单个或全部账号，也可使用定时刷新。
- 在流量不足或连续刷新失败时接收通知。
- 将应用保留在系统托盘，并可选择随 Windows 启动。
- 在浅色、深色和跟随系统主题之间切换。
- 支持简体中文、繁体中文和英语。
- 使用 Windows 凭据管理器安全保存流量查询 URL。

## 使用要求

- 64 位 Windows。
- Just My Socks 流量查询 URL。

## 从源码构建

安装 Rust stable 和 Visual C++ Build Tools，然后运行：

```powershell
cargo build --release
```

可执行文件将生成到 `target\release\quota-dock.exe`。

如需在完成 Release 构建后创建 Windows 安装程序，请运行：

```powershell
iscc.exe installer\setup.iss
```

推送与 `Cargo.toml` 版本一致的标签（例如 `v0.1.0`）后，GitHub Actions 会创建包含安装包及其 SHA-256 校验文件的 GitHub Release。

## 使用方法

1. 启动 QuotaDock。
2. 在总览页选择“添加账号”。
3. 输入账号名称和 Just My Socks 流量查询 URL。
4. 选择“测试连接”，然后保存账号。
5. 通过窗口或托盘菜单刷新流量数据。

默认情况下，关闭窗口会将应用隐藏到系统托盘。要完全关闭应用，请使用托盘菜单中的“退出”。

## 隐私

QuotaDock 将流量查询 URL 存储在 Windows 凭据管理器中，配置和缓存文件不会保存查询 URL。

日志会避免记录完整查询 URL、Token、Cookie 和原始服务商响应。

## 故障排查

- 如果应用无法启动，请从 PowerShell 运行 `target\release\quota-dock.exe`，并检查 `%LOCALAPPDATA%\QuotaTray\logs`。
- 如果流量数据过期，请使用“立即刷新”，并在账号编辑器中测试查询 URL。
- 如果移动应用后开机启动失效，请先关闭再重新启用“随 Windows 启动”。
- 如果第二次启动没有显示已有窗口，请从托盘退出 QuotaDock 后重新启动。
