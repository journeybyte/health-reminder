# health-reminder

轻量健康提醒助手（Windows / macOS 桌面）：**久坐起身 · 喝水 · 护眼 20-20-20** —— Rust + GPUI 原生应用，托盘 / 菜单栏常驻、无 WebView、启动快、占用低。

[English (default)](README.md) · [项目文档](docs/PROJECT.md) · [AGENTS.md](AGENTS.md) · [贡献指南](CONTRIBUTING.md) · [后续计划 / Roadmap](docs/ROADMAP.md) · [应用细节与验证记录](app/README.md)

![主页面（中文界面）](app/docs/zh-CN/main.png)

## 特性

- **三档提醒**，间隔 / 开关都能自定义：护眼 20-20-20（带 20 秒倒计时环，归零自动关）、喝水、久坐起身
- **中英双语界面**：默认跟随系统语言；主页面底部「自动 · 中文 · English」随时切换，主页面、提醒卡片、托盘菜单立即生效并写入配置
- **主页面**：启动默认打开；三档实时倒计时 + 进度条；每档「重置计时 / 立即提醒」；顶部「重置全部」；底部通用设置（护眼倒计时、推迟时长、离开重置、开机自启、语言）
- **数字框直接改**：−/＋ 步进 1，或点数字框直接输入（原值变蓝底白字“选中”，打字替换；回车 / 点别处确认，Esc 取消）
- **提醒卡片**：屏幕右下角无边框置顶小窗，滑入动画；「完成 / 推迟 N 分钟」；倒计时归零自动关
- **提醒期间暂停**：卡片开着时所有倒计时冻结（该档显示「提醒中…」，其它档「暂停中」）；完成后该档从现在重新计时，其它档顺延暂停时长
- **空闲检测**：键鼠空闲超过阈值自动暂停计时，回来后重置全部计时
- **托盘常驻**：Windows 与 macOS 交互一致 —— 左键单击托盘 / 菜单栏图标打开主页面（已开着则还原 / 提到前台），右键弹菜单（打开主页面 / 立即护眼 / 喝水 / 起身（测试）/ 退出）；关掉主页面只是收进托盘 / 菜单栏（macOS 只驻留顶部状态栏，不占 Dock 图标）
- **系统集成**：单实例、开机自启（Windows 写 HKCU Run 注册表项；macOS 写 `~/Library/LaunchAgents` 下的 LaunchAgent，均无需管理员）、配置持久化（Windows `%APPDATA%\health-reminder\config.json`；macOS `~/Library/Application Support/health-reminder/config.json`）
- **小体积**：Windows release exe 约 13–14 MB，无控制台窗口；macOS 为 Apple Silicon + Intel 通用二进制（一个 `.app` 同时跑两种芯片）；线性图标为内嵌 SVG，应用图标多尺寸（Windows 9 个尺寸 16–256 嵌进 exe；macOS `.icns` 16–1024 打进 .app）

| 提醒卡片（喝水 / 久坐 / 护眼） | 应用图标 |
| --- | --- |
| ![cards](app/docs/zh-CN/cards.png) | ![app-icon](app/docs/app-icon.png) |

> 仓库默认的 [README.md](README.md) 与 `app/docs/` 下的截图都是英文界面；中文界面截图在上面这张及 `app/docs/zh-CN/` 目录里。

## 下载 / 快速开始

从 [Releases](../../releases) 下载对应平台的安装包（每个版本同时提供 `SHA256SUMS.txt` 校验文件）：

| 平台 | 文件 | 用法 |
| --- | --- | --- |
| Windows 10 / 11 x64 | `health-reminder-v*-windows-x64.exe` | 免安装单文件 exe，下载后直接运行，不需要安装器或额外文件 |
| macOS（Apple Silicon + Intel 通用） | `health-reminder-v*-macos-universal.dmg` | 打开 DMG，把 `HealthReminder.app` 拖进「应用程序」后打开 |

**Windows 提示**：exe 暂未做代码签名，若被 SmartScreen 拦截，点「更多信息 → 仍要运行」即可。

**关于 macOS 签名**：按商业软件的常规做法，正式分发需要 Apple Developer Program（$99/年）的 Developer ID 证书做签名 + 公证。
本仓库的 CI 已内置这条路径：只要在 GitHub 仓库 Secrets 里配上 `MACOS_CERT_P12`、`MACOS_CERT_PASSWORD`、`MACOS_SIGN_IDENTITY`、
`MACOS_NOTARY_APPLE_ID`、`MACOS_NOTARY_TEAM_ID`、`MACOS_NOTARY_PASSWORD`，构建时就会自动走「Developer ID 签名 → notarytool 公证 → staple」，用户双击即可打开。
**没配这些 secrets 时**，CI 使用 **ad-hoc 签名**：不需要任何开发者账号、功能完全一致，只是没有 Apple 公证背书，从浏览器下载后首次打开会被 Gatekeeper 拦一下——macOS 15 及以上到「系统设置 → 隐私与安全性」点「仍要打开」（macOS 14 及更早：右键点 App → 选「打开」→ 再点「打开」），或者执行：

```bash
xattr -dr com.apple.quarantine /Applications/HealthReminder.app
```

从源码构建：

- Windows（需要 Rust stable + MSVC Build Tools + Windows SDK）：

  ```powershell
  cd app
  cargo build --release
  .\target\release\health-reminder.exe
  ```

- macOS（需要 Rust stable + Xcode Command Line Tools）：

  ```bash
  cd app
  cargo build --release           # 本机架构
  ./target/release/health-reminder
  ```

  想要通用的 `.app`（两种架构合并 + 图标 + Info.plist）就照 `.github/workflows/build-release.yml` 里 `macos-universal` job 的脚本走一遍即可

**测试**：在 `app/` 下执行 `cargo test` 运行单元测试（配置范围、CLI 解析、i18n、计时状态机）；界面行为请用下面的调试参数手工验证（清单见 [CONTRIBUTING.md](CONTRIBUTING.md)）。常用命令行参数（调试覆盖值只在本进程生效，不写回配置）：

| 参数 | 说明 |
| --- | --- |
| `--hidden` | 启动只驻留托盘，不打开主页面 |
| `--autostart` | 开机自启时系统会带的参数（等同 `--hidden`） |
| `--lang zh\|en\|auto` | 本次进程临时指定界面语言（不写回配置）；`auto` 跟随系统 |
| `--log <文件>` | 日志路径（默认系统临时目录下的 `health-reminder.log`，Windows 为 `%TEMP%\health-reminder.log`） |
| `--eye-sec` / `--water-sec` / `--stand-sec <秒>` | 把对应提醒间隔改到指定秒数（看弹窗用） |
| `--countdown <秒>` / `--snooze <秒>` / `--idle-sec <秒>` | 覆盖护眼倒计时 / 推迟时长 / 空闲阈值 |
| `--help` | 查看用法 |

## 配置

`%APPDATA%\health-reminder\config.json`（Windows）/ `~/Library/Application Support/health-reminder/config.json`（macOS）。改完重启生效；主页面里的设置会即时保存：

| 字段 | 默认 | 范围 | 说明 |
| --- | --- | --- | --- |
| `eye_enabled` / `water_enabled` / `stand_enabled` | `true` | — | 三档提醒开关 |
| `eye_interval_min` | 20 | 1–120 | 护眼间隔（分钟） |
| `eye_countdown_sec` | 20 | 1–60 | 护眼倒计时（秒） |
| `water_interval_min` | 60 | 1–240 | 喝水间隔（分钟） |
| `stand_interval_min` | 60 | 1–240 | 久坐起身间隔（分钟） |
| `snooze_min` | 5 | 1–30 | 「推迟」后再提醒（分钟） |
| `idle_reset_min` | 3 | 1–30 | 键鼠空闲多久算离开（分钟） |
| `language` | `"auto"` | `"auto"` / `"zh"` / `"en"` | 界面语言；`"auto"` 跟随系统语言 |

## 目录结构

```
health-reminder/
├─ app/                   # 正式应用（Rust + GPUI），细节见 app/README.md
│  ├─ src/                # main / main_window / card / config / i18n / reminder / platform（Windows + macOS 两套实现）/ assets
│  ├─ assets/             # icons/*.svg（界面线性图标）+ brand/（应用图标矢量源与产物：ico / icns / tray-*.rgba）
│  ├─ build.rs            # Windows：把 app.ico 编进 exe 资源
│  └─ docs/               # 截图：默认英文；zh-CN/ 下是中文界面
├─ tools/icon-gen/        # 图标生成器：icon.svg → app.ico / app.icns / tray-32.rgba / tray-22.rgba / 预览图
├─ docs/                 # 项目文档（PROJECT / ARCHITECTURE / COMPONENT / VALIDATION）+ ROADMAP.md
├─ .github/workflows/     # GitHub Actions：构建 Windows exe + macOS 通用 .app，tag 时汇总发 Release
├─ LICENSE                # MIT
└─ README.md（英文，默认）/ README.zh-CN.md（简体中文）
```

## 路线图

后续增强（全屏 / 勿扰 / 锁屏延后提醒、多显示器跟随鼠标所在屏、喝水 / 久坐可选倒计时、每日统计）的方案与排期见 [docs/ROADMAP.md](docs/ROADMAP.md)。

## 致谢

- [GPUI](https://github.com/zed-industries/zed)（Zed 的 Rust 界面框架）与 `gpui_platform`
- [tray-icon](https://github.com/tauri-apps/tray-icon)（托盘图标 / 菜单）
- 界面图标为本项目自绘的线性 SVG（24×24）

## License

[MIT](LICENSE) © 2026 journeybyte
