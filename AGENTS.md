# AGENTS.md

本仓库的 AI 编码代理与开发者文档入口：行为准则、技术栈、场景导航、常用命令、测试方式与注意事项。

## 行为准则

冲突时的优先级：正确性（含可验证）> 最小改动 > 简洁。为验证正确性写的测试、为定位而扫的目录，不算超出范围。

### 1. Think Before Coding

**先核实前提，再动手。**

- 开发前先看场景导航，只读与任务相关的文档
- 命令、路径、版本一律取自项目配置文件；找不到就问，不猜
- 前提有误或信息缺失时先指出并说明依据，不按错误前提硬做
- 区分事实、推断与主观偏好；数字和结论说明来源，无法核实的标为推断
- 卡住就停下说清卡点；有多种理解时列出可能，不默认其中一种

### 2. Simplicity First

**先做最小实现，按需扩展。**

- 只实现本次需求，不提前加"以后可能用"的配置与抽象
- 单处逻辑不抽公共方法；相同逻辑出现第 2 次时再抽取并说明取舍
- 新增依赖前先说明现有依赖为什么做不到；不为不会发生的场景写兜底

### 3. Surgical Changes

**只改与任务直接相关的代码。**

- 改某个目录前，先看同目录已有文件的写法，沿用现有风格
- 只做任务内的改动，不重构没坏的部分、不做"顺手优化"
- 发现无关死代码或问题，指出来但不动；自检 diff 每行都能对应到任务

### 4. Goal-Driven Execution

**先定义"做对了"的标准，再实现并验证。**

- 加功能 → 先写清验收条件，再实现
- 修 bug → 先写能复现的失败用例，定位根因后修复，改完必须转绿；无法自动化时写出可复现的手动步骤；不只处理表面症状
- 重构 → 先确认行为不变，用测试或 diff 验证
- 多步任务列计划：1. [步骤] → verify: [检查]

## 技术栈概览

- 语言：Rust stable；`app` 使用 edition 2024，`tools/icon-gen` 使用 edition 2021
- 桌面界面：`gpui` 0.3 + `gpui_platform` 0.3（原生窗口，无 WebView）；托盘 `tray-icon` 0.29；线程通信 `async-channel` 2.5
- 配置：`serde` 1 + `serde_json` 1，持久化到 `config.json`
- Windows 专用：`windows` 0.62（Win32 API，启用了 Foundation / Globalization / Graphics_Gdi / UI_WindowsAndMessaging / UI_Input_KeyboardAndMouse / System_SystemInformation / System_Registry）、`raw-window-handle` 0.6；构建依赖 `winresource` 0.1（仅 Windows）
- 图标工具 `tools/icon-gen`：`resvg` / `usvg` 0.49、`tiny-skia` 0.12，把 SVG 光栅化为 ico / icns / tray RGBA / 预览图
- 构建与发布：GitHub Actions（`windows-latest`、`macos-latest`、`ubuntu-latest`）；无前端构建链、无网络与数据库依赖

## 场景导航表

| 场景 | 何时查阅 | 文档路径 |
| --- | --- | --- |
| 项目概览、目录结构、配置位置、构建与发布 | 第一次接手，或需要定位目录 / 产物 / CI 流程 | [docs/PROJECT.md](docs/PROJECT.md) |
| 跨模块架构、线程模型、状态机、窗口行为 | 改调度 / 托盘 / 卡片 / 主窗口交互，或需要理解数据流 | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| 模块职责与复用约定 | 新增或修改提醒档位、文案、图标、平台能力 | [docs/COMPONENT.md](docs/COMPONENT.md) |
| 数值范围与输入校验 | 改配置上下限、CLI 调试参数、主页面数字输入 | [docs/VALIDATION.md](docs/VALIDATION.md) |
| 参与贡献、验证要求、发布流程 | 提 PR、发版本、改 CI | [CONTRIBUTING.md](CONTRIBUTING.md) |
| 漏洞报告与支持版本 | 报告安全问题 | [SECURITY.md](SECURITY.md) |
| 版本变更记录 | 查版本差异、整理发布说明 | [CHANGELOG.md](CHANGELOG.md) |
| 后续增强计划与验收标准 | 选功能、看某项增强要改哪些文件 | [docs/ROADMAP.md](docs/ROADMAP.md) |
| 详细行为、日志节点与手工验证记录 | 核对历史验证结论与已知限制 | [app/README.md](app/README.md) |

## 常用命令

```powershell
# 构建（产物 app\target\release\health-reminder.exe；--locked 与 CI 一致）
cd app
cargo build --release --locked

# 本地校验（与 CI verify job / .githooks/pre-push 同款）
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked

# 调试运行：覆盖值只在本进程生效、不写回配置
cargo run --release -- --eye-sec 6 --countdown 4 --idle-sec 3600

# 改 app/assets/brand/icon.svg 后重新生成 ico / icns / tray-*.rgba / 预览图
cd ..\tools\icon-gen
cargo run --release
```

- 命令来源：`app/Cargo.toml`、`tools/icon-gen/Cargo.toml`、`.github/workflows/build-release.yml`；仓库没有 `Makefile` / `justfile` / `xtask`
- 应用 CLI 参数：`--hidden`、`--autostart`、`--lang zh|en|auto`、`--log <文件>`、`--eye-sec`、`--water-sec`、`--stand-sec`、`--countdown`、`--snooze`、`--idle-sec`、`--help`（解析见 `app/src/main.rs::parse_args`）
- macOS 通用 `.app` 的合并、签名、公证与打包脚本只存在于 `.github/workflows/build-release.yml` 的 `macos-universal` job

## 测试方式

- 单元测试：`cd app && cargo test --locked`，测试写在对应模块的 `#[cfg(test)] mod tests`（配置范围与默认值、CLI 参数解析、i18n 文案、`NumField::range` 与 `Config::sanitized` 的范围一致性、`AppState` 计时状态机与到期判定、主窗口尺寸适配）；无 GUI 自动化测试
- 本地门禁：`.githooks/pre-push` 在 `git push` 前依次跑 fmt → clippy（`-D warnings`）→ `cargo test` → `cargo build --release --locked`，任一步失败即阻止推送；用 `git config core.hooksPath .githooks` 启用（非 Windows 检出需 `chmod +x .githooks/pre-push`），紧急可 `git push --no-verify` 跳过，也可 `git hook run pre-push` 手动触发
- CI：`verify` job（windows-latest，所有事件都跑）先跑 `cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`；`windows-x64` / `macos-universal` 在 `needs: verify` 之后执行，且只在 `pull_request`、`v*` tag、`workflow_dispatch` 上跑（`push main` 只跑 verify，避免推 main + tag 时同一 commit 重复构建、争抢 macOS runner）；workflow 级 `concurrency` 按 ref 分组，同一 ref 的新 run 会取消旧 run；本地与 CI 校验命令变更时两边同步
- 平台差异限制：Windows 本机无法编译 macOS 目标（`gpui_platform_apple` 需要 macOS 工具链编译着色器），macOS 可编译性只能由 CI 的 `macos-universal` job 验证
- 手工验证：用调试参数把提醒缩短到秒级，观察主页面倒计时与卡片，并核对日志（默认 `%TEMP%\health-reminder.log`）：`interval_elapsed`、`popup_opened`、`popup_closed reason=done|snooze|countdown_finished`、`timers_reset`、`idle_paused` / `idle_resumed`、`settings_saved`、`language_set`、`config_parse_error`
- 历史验证记录与已知限制见 `app/README.md`；新增增强项按 `docs/ROADMAP.md` 对应条目的「验收」逐项手工验证

## 注意事项

- 代码风格：Rust edition 2024，沿用同目录现有写法与中文文档注释；不引入未使用的依赖
- 平台差异收敛在 `app/src/platform.rs`（Windows / macOS 两套 `#[cfg]` 实现并同名导出）；`app/build.rs` 对 `winresource` 的引用必须用 `#[cfg(windows)]` 编译期裁掉，保证 macOS 宿主可编译
- 文案集中在 `app/src/i18n.rs::Texts`（`ZH` / `EN` 字段一一对应，漏字段编译失败）；提醒的配色、图标、间隔等属性集中在 `app/src/reminder.rs::Kind`
- 数值范围在 `app/src/config.rs::Config::sanitized` 与 `app/src/main_window.rs::NumField::range` 各有一份定义，改范围必须同步（见 `docs/VALIDATION.md`）
- `AppState` 用 `Rc<RefCell<_>>` 只在 UI 线程共享；调度器、卡片、主页面都通过 `AppState` 方法改计时（卡片打开期间倒计时暂停的语义见 `docs/ARCHITECTURE.md`）
- 安全边界：无网络请求、不上传用户数据；开机自启只写当前用户项（Windows `HKCU\...\Run` / macOS `~/Library/LaunchAgents`，无需管理员）；macOS 签名与公证凭据只从 GitHub Secrets 读取，不入库
- `gpui_platform` 必须启用 `font-kit` feature（`app/Cargo.toml`）：缺它时 macOS 后端退化为 `NoopTextSystem`，界面控件正常但所有文字不渲染；Windows 的 DirectWrite 文本系统不受影响
- 分支与提交：主分支 `main`；提交信息沿用历史风格（英文、Conventional Commits 前缀，如 `feat(i18n):` / `fix(build):` / `docs:` / `chore:`）；PR 会触发 CI 的 `verify`、`windows-x64`、`macos-universal`，合并前必须通过
- 发布：版本号取自 `app/Cargo.toml`；推送 `v*` tag 触发 CI 创建 GitHub Release，发布前同步 `CHANGELOG.md`
