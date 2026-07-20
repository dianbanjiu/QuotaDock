# QuotaDock

[English](README.md) | [简体中文](README.zh-CN.md)

QuotaDock 是一款使用 Rust + Slint 开发的 Windows 订阅流量监控托盘应用。

## 当前范围

当前实现提供以下功能：

- Rust 2024 Cargo 项目。
- Slint 主窗口和 `SystemTrayIcon`。
- 托盘菜单显示当前账号、剩余流量、预计重置日期，并提供刷新、总览、设置、暂停/恢复、开机启动和退出操作。
- 为正常、警告、严重和错误状态提供预设托盘图标。
- 默认在请求关闭窗口时隐藏到托盘；禁用“关闭到托盘”后，关闭按钮将退出应用。
- 基于 Windows 命名 Mutex 的单实例保护，并通过轻量级命名事件激活主实例窗口。
- 基础 `tracing` 初始化。
- 分层的源码目录结构。
- 与 UI 无关的账号、服务商、查询状态和流量快照领域模型。
- 服务商注册表和 `SubscriptionProvider` 抽象。
- Just My Socks 流量查询，包含 URL 验证、响应大小限制、安全的流量计算以及仅记录主机名的日志。
- 使用本地时区计算预计重置日期。
- 在 `%APPDATA%/QuotaTray/config.json` 中存储 JSON 配置。
- 在 `%LOCALAPPDATA%/QuotaTray/cache.json` 中存储 JSON 缓存。
- 在 `%LOCALAPPDATA%/QuotaTray/logs/` 下提供文件日志支持。
- 使用临时文件和 `.bak` 备份原子写入配置与缓存。
- 配置默认值、版本管理和迁移框架。
- 在 `CredentialStore` 抽象后通过 Windows 凭据管理器存储查询 URL。
- 展示层账号卡片 ViewModel 和设置状态映射，避免领域类型进入 Slint。
- 集中的流量字节数和比例格式化，支持十进制 GB 与二进制 GiB 显示。
- 紧凑的顶部工具栏导航，包含总览、设置、全部刷新和添加账号操作；全宽 92px 单行账号卡片包含 46px 服务商图标、相邻的账号信息和状态、剩余/总流量、更新时间及右对齐操作区。
- 内置 SVG 操作图标使用固定的居中容器而非字体基线；窗口级延迟 Tooltip 浮层可让操作提示和完整账号时间戳显示在卡片与滚动区域的裁剪边界之外。
- 账号详情保留从左侧开始的有界流量进度，明确显示已用/剩余流量，并区分未知和超额状态。
- 紧凑的账号详情页明确显示流量总量与百分比、重置和上次成功元数据、最近错误、刷新/编辑/删除操作及轻量级历史记录占位区域。
- 可感知服务商的独立账号编辑器，支持添加和编辑 Just My Socks 账号、测试未保存的连接数据、验证字段、删除已保存账号以及确认放弃更改。
- 多账号卡片支持单账号刷新、查看详情、编辑、连接测试、启用/禁用以及确认删除。
- 事务式账号持久化将查询 URL 保存在凭据管理器中，并在删除账号时移除对应凭据、缓存和刷新计划。
- 自动将旧版单账号配置结构迁移为带版本的账号数组，同时保留凭据键。
- 分组设置卡片使用紧凑且垂直居中的控件，仅为上下文默认值和告警阈值保留说明；更改立即生效，保存失败显示在页面标题区域，保存成功后不保留常驻状态文本。
- 集中管理简体中文（`zh-CN`）、繁体中文（`zh-TW`）和英语（`en`）翻译，窗口、托盘、状态、验证和通知文本会立即更新；配置只保存语言代码，未知语言回退到英语。
- 响应式布局支持 760×500 的最小窗口尺寸，对过长的账号和状态文本进行省略，仅在内容溢出时保留滚动，并让顶部导航和操作按钮按照正常 Tab 顺序获得键盘焦点。
- 手动刷新和连接测试命令通过 `invoke_from_event_loop` 将后台结果同步到 Slint。
- 使用单线程 Tokio 刷新调度器，通过命令驱动手动刷新、自动刷新、暂停/恢复、设置重载和关闭。
- 按账号去重刷新请求，并在刷新失败后保留缓存快照。
- 对低流量、严重低流量和流量耗尽状态发出告警，并持久化重复通知抑制状态。
- 连续刷新失败达到阈值时通知，下次刷新成功后重置。
- 根据预计重置日期附近已用流量的大幅下降检测流量重置，并清除新周期的旧告警状态。
- Windows Toast 通知集成，并对失败日志进行脱敏。
- 使用 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 和 `--background` 参数实现当前用户级 Windows 开机启动。
- 当程序位置发生变化时，开机启动注册表协调逻辑会重写当前可执行文件路径。

## 构建

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all
cargo build --release
```

对于 Windows MSVC 目标，Visual C++ Build Tools 必须提供 `link.exe`。对于 GNU 目标，链接器必须能够使用 MinGW Windows 导入库。

## 打包

Release 构建会嵌入来自 `resources/windows/app.rc` 的 Windows 应用图标和版本元数据。

完成 Release 构建后生成安装程序：

```powershell
cargo build --release
iscc.exe installer\setup.iss
```

安装程序输出到 `target/installer/QuotaDockSetup-0.1.0.exe`。它会为当前用户安装到 `%LOCALAPPDATA%\Programs\QuotaDock`，创建开始菜单快捷方式，并提供使用 `--background` 参数启动的可选当前用户开机启动任务。

卸载时会删除程序文件和开机启动注册表值。默认保留用户配置、缓存、日志和 Windows 凭据管理器条目；卸载程序会在删除 `%APPDATA%\QuotaTray`、`%LOCALAPPDATA%\QuotaTray` 和已保存的账号凭据前询问用户。

## 使用方法

1. 从开始菜单或 `target\release\quota-dock.exe` 启动 QuotaDock。
2. 在总览页选择“添加账号”。
3. 输入账号名称和 Just My Socks 流量查询 URL。
4. 使用“测试连接”验证 URL，然后保存。
5. 通过窗口或托盘菜单中的“立即刷新”执行手动刷新。

启用“关闭到托盘”时，窗口关闭按钮会将窗口隐藏到托盘。禁用该选项可让关闭按钮退出应用，也可以使用托盘菜单中的“退出”；两种退出路径都会停止调度器并释放单实例保护。

## 隐私

QuotaDock 将 Just My Socks 查询 URL 存储在 Windows 凭据管理器中。`config.json` 仅存储凭据键、账号元数据和非敏感偏好设置。缓存文件存储流量快照和告警计数器，不包含查询 URL。

日志不得包含完整查询 URL、Token、Cookie 或原始服务商响应。服务商日志仅限主机级请求上下文和经过脱敏的错误。

## 故障排查

- 如果应用无法启动，请从 PowerShell 运行 `target\release\quota-dock.exe`，并检查 `%LOCALAPPDATA%\QuotaTray\logs`。
- 如果流量数据过期，请使用“立即刷新”，并通过账号操作或编辑器中的“测试”检查查询 URL。
- 如果开机启动无效，请先关闭再重新开启“随 Windows 启动”；QuotaDock 会使用当前可执行文件路径重写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\QuotaDock`。
- 如果移动安装位置后仍从旧路径启动，请先运行一次新位置的可执行文件，然后重新启用“随 Windows 启动”。
- 如果第二次启动没有显示已有窗口，请从托盘退出 QuotaDock 后重新启动。

## 架构

依赖方向如下：

```text
Slint UI -> Presentation -> Services -> Domain -> Providers / Infrastructure
```

UI 回调只发出展示层命令。HTTP、配置、缓存、凭据、通知、注册表访问和单实例 IPC 均不进入 Slint 文件。服务商实现在数据到达服务层或 UI 映射前，将服务商特定响应转换为 `TrafficSnapshot`。

## 扩展服务商

添加其他服务商时：

1. 在 `src/domain/provider.rs` 中添加 `ProviderKind` 变体和凭据结构。
2. 在 `src/providers/` 中实现 `SubscriptionProvider`。
3. 在 `src/providers/registry.rs` 或服务构建路径中注册服务商。
4. 添加服务商专用测试，覆盖 HTTP 状态处理、响应验证、敏感日志和流量计算。
5. 通过展示层/服务层状态和服务商专用表单扩展账号编辑器，绝不能让 UI 直接调用服务商或基础设施代码。

## 发布版测量

以下数据于 2026-07-19 在 Windows 上测得。测试使用 `target\release\quota-dock.exe`、临时 `APPDATA` 和 `LOCALAPPDATA`，且未配置账号：

- 可执行文件大小：11,901,440 字节。
- 安装程序大小：6,955,607 字节。
- 预热 5 秒后采样 5 秒的空闲 CPU：单核的 0.000%。
- 工作集：99.97 MB。
- 专用内存：90.12 MB。
- 线程：23。
- 句柄：308。
- 10 秒空闲采样后的 TCP 连接数：0。
- 启动采样期间写入的运行时文件：仅 `config.json`；测量的 5 秒空闲期间没有文件发生变化。

内存结果高于最初 30 MB 的工程目标。当前测量表明主要占用来自 GUI/运行时基线，而不是刷新调度或网络活动；未观察到高频轮询、空闲网络请求或持续空闲磁盘写入。布局矩阵覆盖 760px、950px 和 1200px 宽度，简体中文、繁体中文和英语，浅色与深色主题，以及空账号、单账号和多账号状态。窗口打开延迟、手动刷新资源增量和托盘长期稳定性仍需使用真实账号进行交互验证。
