# 变更记录（Changelog）

本文件记录项目的重要变更。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [Semantic Versioning](https://semver.org/lang/zh-CN/)。

## [Unreleased]

暂无。

## [0.1.4] - 2026-12-31

### Fixed

- macOS 隐藏到菜单栏后打不开主页面：菜单栏图标改为与 Windows 一致的左键单击直接展开（右键仍弹菜单，含 Control+单击）；重新打开主窗口时先激活 app 再建窗（避免新窗口被压在其它应用后面），并注册 macOS `on_reopen`（再次从 Finder 打开）走同一条打开路径
- macOS 改为只驻留顶部菜单栏（`with_windowing(WindowingRequest::Headless)` → Accessory 激活策略）：不显示 Dock 图标、不留应用菜单栏，与 `LSUIElement=true` 的打包意图一致
- 主窗口状态过期（`main_open` 仍为 true 但窗口句柄已失效 / 创建失败）时，托盘点击会一直走“提到前台”分支而打不开：`open_main` 先校验窗口句柄是否仍存活，失效则复位状态后重新建窗（日志 `main_state_stale_reset`）

## [0.1.3] - 2026-12-31

### Fixed

- macOS 版界面不显示任何文字（只剩图标、开关与色块）：`gpui_platform` 未启用 `font-kit` feature，macOS 平台后端会静默退化为 `NoopTextSystem`；`app/Cargo.toml` 现在显式为 `gpui_platform` 开启 `font-kit`（Windows 的 DirectWrite 文本系统不受影响）

## [0.1.2] - 2026-12-31

### Changed

- CI：GitHub Actions 依赖升级到 Node 24 主版本（`actions/checkout@v7`、`actions/upload-artifact@v7`、`actions/download-artifact@v8`、`softprops/action-gh-release@v3`），消除 Node.js 20 弃用告警

### Fixed

- 低分辨率 / 高 DPI 缩放下主页面高度超出屏幕被遮挡：打开时按显示器可用工作区（`visible_bounds`，已扣任务栏 / Dock）压缩窗口尺寸，并预留标题栏 / 边框与边缘留白；内容区支持纵向滚动，运行中改分辨率 / 缩放后每秒检查自动适配
- 提醒卡片定位改用显示器可用工作区（`visible_bounds`），去掉写死的任务栏高度预留（`TASKBAR_ALLOWANCE = 56`）

## [0.1.1] - 2026-12-31

### Added

- 单元测试：配置默认值与范围夹取、CLI 参数解析、i18n 文案、`NumField::range` 与 `Config::sanitized` 范围一致性、`AppState` 计时状态机与到期判定
- 本地 pre-push 门禁 `.githooks/pre-push`：push 前依次执行 fmt / clippy（`-D warnings`）/ 单元测试 / release 构建，失败即阻止推送
- CI 新增 `verify` job：fmt / clippy / 单元测试通过后才进入 `windows-x64`、`macos-universal` 构建

### Changed

- CI：`push main` 只跑 `verify`，双平台构建仅在 pull request、`v*` tag 与手动触发时执行；新增按 ref 分组的 `concurrency`，避免同一提交重复构建与 macOS runner 争抢
- 代码对齐 rustfmt 格式并清理 clippy 警告

### Fixed

- 提醒卡片「推迟」按钮文案多一个空格（`推迟 5  分钟` → `推迟 5 分钟`）

## [0.1.0] - 2026-12-31

首个公开版本。

### Added

- 三档健康提醒：护眼 20-20-20（带倒计时环，归零自动关闭）、喝水、久坐起身，每档独立间隔与开关
- 主页面：三档实时倒计时与进度条、重置计时 / 立即提醒 / 重置全部、间隔数字框（步进与直接输入）、通用设置（护眼倒计时、推迟时长、离开重置、开机自启、语言）
- 提醒卡片：主屏右下角无边框置顶小窗，滑入动画，「完成 / 推迟 N 分钟」；提醒期间所有倒计时暂停
- 空闲检测：键鼠空闲超过阈值暂停计时，回来后重置全部计时
- 托盘 / 菜单栏常驻：Windows 左键单击打开主页面、右键菜单；macOS 菜单栏图标弹菜单；关闭主页面仅隐藏到托盘
- 中英双语界面，默认跟随系统语言，可在主页面切换并持久化
- 单实例、开机自启（Windows 当前用户 Run 项 / macOS LaunchAgent）、配置持久化到 `config.json`
- 调试用命令行参数（间隔、倒计时、推迟、空闲阈值、语言、日志路径覆盖）
- Windows x64 与 macOS 通用（Apple Silicon + Intel）构建；GitHub Actions 自动打包并在 `v*` tag 创建 Release
- 图标生成器 `tools/icon-gen`：`icon.svg` → 多尺寸 `app.ico`、`app.icns`、托盘 RGBA 与预览图；界面线性 SVG 图标编译期内嵌
