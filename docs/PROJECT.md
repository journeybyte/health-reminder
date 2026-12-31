# 项目概览（PROJECT）

## 定位

- **health-reminder**：轻量健康提醒桌面应用（Windows 10 / 11 x64、macOS 10.15+ 通用二进制），Rust + GPUI 原生实现，无 WebView，托盘 / 菜单栏常驻
- 三档提醒：护眼 20-20-20（带倒计时环）、喝水、久坐起身；支持主页面设置、提醒卡片、空闲暂停、单实例、开机自启、中英双语
- 仓库 `https://github.com/journeybyte/health-reminder`，许可证 MIT（© 2026 journeybyte），当前版本 `0.1.4`（`app/Cargo.toml`）

## 技术栈

| 层面 | 选型 | 说明 |
| --- | --- | --- |
| 语言 | Rust stable（`app` edition 2024；`tools/icon-gen` edition 2021） | 单一 Rust 二进制应用 + 独立图标生成 crate |
| 界面 | `gpui` 0.3、`gpui_platform` 0.3（启用 `font-kit` feature） | 原生 GPU 桌面界面、窗口与视图实体、`canvas` / `svg` 元素；`gpui_platform` 默认不含 `font-kit`，缺它会退化为 `NoopTextSystem`（macOS 界面控件正常但无文字），须在 `app/Cargo.toml` 显式开启 |
| 托盘 | `tray-icon` 0.29 | Windows 托盘图标与右键菜单、macOS 菜单栏图标 |
| 线程通信 | `async-channel` 2.5 | 托盘 → UI 线程消息、语言切换命令 |
| 配置 | `serde` 1、`serde_json` 1 | `config.json` 读写（`#[serde(default)]` + 范围夹取） |
| Windows 原生 | `windows` 0.62、`raw-window-handle` 0.6 | Win32 API：空闲检测、注册表自启、HWND 置前、弹窗去边框 |
| 图标工具 | `resvg` 0.49、`usvg` 0.49、`tiny-skia` 0.12 | `icon.svg` 光栅化为 ico / icns / 托盘 RGBA / 预览图 |
| 构建脚本 | `winresource` 0.1（仅 Windows 构建依赖） | 把 `app.ico` 编进 exe 资源 |
| CI / 发布 | GitHub Actions | 见下方「构建与发布」 |

## 目录结构

```
health-reminder/
├─ app/                      # 桌面应用 crate（Cargo.toml：health-reminder 0.1.4）
│  ├─ src/                   # 单一二进制，模块见 docs/COMPONENT.md
│  ├─ assets/icons/          # 界面线性 SVG（eye / droplet / stand），编译期由 assets.rs 内嵌
│  ├─ assets/brand/          # 图标源 icon.svg 及生成物 app.ico / app.icns / tray-32.rgba / tray-22.rgba
│  ├─ docs/                  # README 截图：英文默认，zh-CN/ 为中文界面
│  ├─ build.rs               # Windows 下把 app.ico 编进 exe 资源；非 Windows 编译期裁掉 winresource
│  └─ README.md              # 应用运行、日志节点、已验证项与已知限制（中文）
├─ tools/icon-gen/           # 图标生成器 crate：读取 app/assets/brand/icon.svg，写出上述品牌产物 + app/docs/app-icon.png
├─ docs/                     # ROADMAP.md + 本套开发文档（PROJECT / ARCHITECTURE / COMPONENT / VALIDATION）
├─ .githooks/pre-push        # 本地 push 前门禁：fmt / clippy / cargo test / release 构建
├─ .github/workflows/build-release.yml   # CI：verify（fmt / clippy / test）、Windows x64、macOS 通用 .app、tag 发布
├─ AGENTS.md                 # AI 代理与开发者入口（行为准则 + 导航 + 命令 + 注意事项）
├─ CONTRIBUTING.md / SECURITY.md / CHANGELOG.md
├─ README.md（英文，默认）/ README.zh-CN.md（简体中文）
├─ LICENSE（MIT）/ .gitattributes（LF + 二进制标记）/ .gitignore（target、*.log）
```

## 架构模式

- **单进程桌面应用**：GPUI UI 主线程 +（仅 Windows）独立托盘线程，跨线程用 `async_channel`；共享状态 `Rc<RefCell<AppState>>` 只存活在 UI 线程
- **每秒 tick 的调度器**：空闲检测 → 到期判断 → 打开卡片；卡片打开期间所有倒计时暂停，关闭时按原因重排
- **平台抽象层**：`app/src/platform.rs` 按 `#[cfg(windows)]` / `#[cfg(target_os = "macos")]` 提供同名函数（空闲时长、开机自启、单实例锁、窗口置前、弹窗去边框、系统语言）
- **配置驱动 + 编译期内嵌资源**：`config.json` 持久化，CLI 调试覆盖只在进程内生效；SVG 图标与托盘 RGBA 编译期 `include_bytes!`
- 分层、数据流与状态机见 `docs/ARCHITECTURE.md`；模块职责与复用规则见 `docs/COMPONENT.md`；数值范围与校验见 `docs/VALIDATION.md`

## 配置与运行数据

- 配置目录：Windows `%APPDATA%\health-reminder\`，macOS `~/Library/Application Support/health-reminder/`（其它平台回退系统临时目录）
  - `config.json`：字段默认值与合法范围见 `README.md` 的 Configuration 表；加载时 `serde(default)` 补缺省字段、`Config::sanitized()` 夹取范围、解析失败记 `config_parse_error` 并回退默认值
  - `instance.lock`：单实例锁文件（Windows 独占打开；macOS `File::try_lock`）
- 日志：默认系统临时目录下 `health-reminder.log`（Windows 即 `%TEMP%\health-reminder.log`），可用 `--log <文件>` 覆盖；每次启动截断重写，行首是距进程启动秒数
- 开机自启：Windows 写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的 `HealthReminder` 值（`"<exe>" --autostart`）；macOS 写 `~/Library/LaunchAgents/com.journeybyte.health-reminder.plist`
- 命令行调试覆盖（`Config.dev_*`，`#[serde(skip)]` 不落盘）：`--eye-sec` / `--water-sec` / `--stand-sec` / `--countdown` / `--snooze` / `--idle-sec` / `--lang`

## 构建与发布

- CI 触发：`push` 到 `main`、`v*` tag、`pull_request`、`workflow_dispatch`（`.github/workflows/build-release.yml`）
- `verify`（windows-latest，所有触发事件都跑）：`cargo fmt --all -- --check` → `cargo clippy --locked --all-targets -- -D warnings` → `cargo test --locked`（`app` 模块内 `#[cfg(test)]` 单元测试：配置范围与默认值、CLI 解析、i18n、`NumField` 与 `Config::sanitized` 范围一致性、`AppState` 计时状态机与到期判定、主窗口尺寸适配）；`windows-x64`、`macos-universal` 都 `needs: verify`，且只在 `pull_request`、`v*` tag、`workflow_dispatch` 上执行（`push main` 只跑 verify，避免同一 commit 同推 main + tag 时重复构建、争抢 macOS runner）；workflow 级 `concurrency` 按 ref 分组，同一 ref 的新 run 取消旧 run；本地同款门禁见 `.githooks/pre-push`
- `windows-x64`（windows-latest）：`cargo build --release --locked` → 产出 `health-reminder.exe`（图标、产品名、版权等版本资源由 `app/build.rs` 经 `winresource` 嵌入）
- `macos-universal`（macos-latest）：分别构建 `aarch64-apple-darwin` 与 `x86_64-apple-darwin`，`lipo` 合并为通用二进制并组装 `HealthReminder.app`（`LSUIElement=true` 只驻留菜单栏，`LSMinimumSystemVersion` 10.15；运行时 GPUI 侧用 `with_windowing(WindowingRequest::Headless)` 保持 Accessory 激活策略，不显示 Dock 图标）；配置 Apple Developer secrets 时走 Developer ID 签名 + notarytool 公证 + staple（.app 与 .dmg 都做），未配置则 ad-hoc 签名；最后用 `hdiutil` 打成 DMG 安装镜像（内含 Applications 快捷方式）
- `release`（ubuntu-latest，仅 `v*` tag）：把两个平台的产物重命名为带版本号的文件名（`health-reminder-<tag>-windows-x64.exe`、`health-reminder-<tag>-macos-universal.dmg`），生成 `SHA256SUMS.txt`；Release 说明 = `CHANGELOG.md` 当前版本段落 + 下载表 + 平台注意事项，由 `softprops/action-gh-release@v3` 发布
- 版本号只在 `app/Cargo.toml` 维护；图标修改后的再生成流程见 `tools/icon-gen` 与 `docs/COMPONENT.md`
