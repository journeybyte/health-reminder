# 贡献指南（CONTRIBUTING）

感谢愿意改进 health-reminder。本文件说明本地环境、提交规范、验证要求与发布流程；行为准则与文档导航见 [AGENTS.md](AGENTS.md)，项目结构与架构约定见 [docs/PROJECT.md](docs/PROJECT.md)。

## 环境准备

| 平台 | 需要安装 | 说明 |
| --- | --- | --- |
| Windows 10 / 11 x64 | Rust stable（MSVC 工具链 `x86_64-pc-windows-msvc`）、MSVC Build Tools、Windows SDK | `app/build.rs` 在 Windows 下用 `winresource` 把 `app.ico` 编进 exe 资源（缺 `rc.exe` 只告警，不阻断构建） |
| macOS | Rust stable（`aarch64-apple-darwin`、`x86_64-apple-darwin`）、Xcode Command Line Tools | 通用 `.app` 由 CI 的 `lipo` 脚本合并与组装 |

- 不需要 Node / Python / 数据库；Rust 工具链以 CI 的 `dtolnay/rust-toolchain@stable` 为准
- 仓库没有 `Makefile` / `justfile` / `xtask`，构建与运行只用 Cargo

## 本地构建与运行

```powershell
# 构建（Windows 产物 app\target\release\health-reminder.exe；--locked 与 CI 一致）
cd app
cargo build --release --locked

# 调试运行：把提醒缩短到秒级，覆盖值只在本进程生效、不写回配置
cargo run --release -- --eye-sec 6 --countdown 4 --idle-sec 3600 --log .\health-reminder.log
```

- 调试参数：`--hidden`、`--autostart`、`--lang zh|en|auto`、`--log <文件>`、`--eye-sec`、`--water-sec`、`--stand-sec`、`--countdown`、`--snooze`、`--idle-sec`（解析见 `app/src/main.rs::parse_args`）
- 改图标（`app/assets/brand/icon.svg`）后在 `tools/icon-gen` 执行 `cargo run --release`，并提交重新生成的 `app.ico`、`app.icns`、`tray-*.rgba`、`app/docs/app-icon.png`

## 分支与提交

- 主分支为 `main`，发布版本以 `v*` tag 标记；仓库未配置 PR 模板与 CODEOWNERS
- 提交信息沿用现有风格（英文、Conventional Commits 前缀，可选 scope）：`feat(i18n): ...`、`fix(build): ...`、`docs: ...`、`chore: ...`
- 一个提交只做一件事；提 PR 时说明变更目的、验证方式与影响范围

## 检查与测试要求

- 无自动化测试：仓库没有 `#[test]` / `tests/`，CI 不运行测试，只在 PR、push `main`、`v*` tag 与手动 `workflow_dispatch` 上执行 `windows-x64` 与 `macos-universal` 两个构建 job
- 合并前 CI 的 `Build & Release` 必须通过（`release` job 仅在 tag 上运行）
- 涉及界面或调度的改动，按需手工验证并在 PR 中写明结果：
  1. `cargo build --release --locked` 通过
  2. 用 `--eye-sec` / `--water-sec` / `--stand-sec` 缩短间隔触发对应卡片，确认主页面倒计时、「提醒中… / 暂停中」与卡片按钮正常
  3. 核对日志（默认 `%TEMP%\health-reminder.log`）：`interval_elapsed`、`popup_opened`、`popup_closed reason=...`、`timers_reset`、`settings_saved`、`language_set`
  4. 改动配置或输入范围时按 `docs/VALIDATION.md` 的检查清单验证越界与重启后持久化
  5. 改动平台代码时确认 Windows 与 macOS 目标都能编译（macOS 侧以 `macos-universal` CI job 为准）
- 历史验证记录与已知限制见 `app/README.md`

## 发布流程

1. 更新 `CHANGELOG.md`（Keep a Changelog 结构，版本倒序，未发布变更放 `Unreleased`）
2. 修改 `app/Cargo.toml` 的 `version` 并提交
3. 创建带注释的 tag 并推送，例如 `git tag -a v0.1.0 -m "v0.1.0"` → `git push origin v0.1.0`
4. CI 的 `Build & Release` 自动执行：构建 Windows 单文件 exe 与 macOS 通用 DMG，`release` job 重命名产物、生成 `SHA256SUMS.txt`，并用 `CHANGELOG.md` 当前版本段落生成 Release 说明后创建 GitHub Release
5. macOS 签名：在仓库 Secrets 配置 `MACOS_CERT_P12`、`MACOS_CERT_PASSWORD`、`MACOS_SIGN_IDENTITY`、`MACOS_NOTARY_APPLE_ID`、`MACOS_NOTARY_TEAM_ID`、`MACOS_NOTARY_PASSWORD` 后自动走 Developer ID 签名 + notarytool 公证 + staple；未配置时为 ad-hoc 签名

## 文档维护

改动涉及结构、技术栈、命令、配置或约定时，同步更新对应文档：`docs/PROJECT.md`（概览 / 目录 / 发布）、`docs/ARCHITECTURE.md`（分层 / 数据流 / 状态机）、`docs/COMPONENT.md`（模块职责与复用）、`docs/VALIDATION.md`（范围与校验）；面向用户的功能说明同步 `README.md` 与 `README.zh-CN.md`。
