# health-reminder

轻量健康提醒助手（Windows 桌面）：**久坐起身 · 喝水 · 护眼 20-20-20** —— Rust + GPUI 原生应用，托盘常驻、无 WebView、启动快、占用低。

[English](README.en.md) · [后续计划 / Roadmap](docs/ROADMAP.md) · [应用细节与验证记录](app/README.md)

![主页面](app/docs/main.png)

## 特性

- **三档提醒**，间隔 / 开关都能自定义：护眼 20-20-20（带 20 秒倒计时环，归零自动关）、喝水、久坐起身
- **主页面**：启动默认打开；三档实时倒计时 + 进度条；每档「重置计时 / 立即提醒」；顶部「重置全部」；底部通用设置（护眼倒计时、推迟时长、离开重置、开机自启）
- **数字框直接改**：−/＋ 步进 1，或点数字框直接输入（原值变蓝底白字“选中”，打字替换；回车 / 点别处确认，Esc 取消）
- **提醒卡片**：屏幕右下角无边框置顶小窗，滑入动画；「完成 / 推迟 N 分钟」；倒计时归零自动关
- **提醒期间暂停**：卡片开着时所有倒计时冻结（该档显示「提醒中…」，其它档「暂停中」）；完成后该档从现在重新计时，其它档顺延暂停时长
- **空闲检测**：键鼠空闲超过阈值自动暂停计时，回来后重置全部计时
- **托盘常驻**：左键单击打开主页面（已开着则还原 / 提到前台），右键菜单（打开主页面 / 立即护眼 / 喝水 / 起身（测试）/ 退出）；关掉主页面只是收进托盘
- **系统集成**：单实例、开机自启（HKCU Run，无需管理员）、配置存 `%APPDATA%\health-reminder\config.json`
- **小体积**：release exe 约 13 MB，无控制台窗口；线性图标为内嵌 SVG，应用图标 9 个尺寸（16–256）嵌进 exe

| 提醒卡片（喝水 / 久坐 / 护眼） | 应用图标 |
| --- | --- |
| ![cards](app/docs/cards.png) | ![app-icon](app/docs/app-icon.png) |

## 下载 / 快速开始

从 [Releases](../../releases) 下载 `health-reminder-windows-x64.zip`，解压后直接运行 `health-reminder.exe`（Windows 10 / 11 64 位）。

从源码构建（需要 Rust stable + MSVC Build Tools + Windows SDK）：

```powershell
cd app
cargo build --release
.\target\release\health-reminder.exe
```

常用命令行参数（调试覆盖值只在本进程生效，不写回配置）：

| 参数 | 说明 |
| --- | --- |
| `--hidden` | 启动只驻留托盘，不打开主页面 |
| `--autostart` | 开机自启时系统会带的参数（等同 `--hidden`） |
| `--log <文件>` | 日志路径（默认 `%TEMP%\health-reminder.log`） |
| `--eye-sec` / `--water-sec` / `--stand-sec <秒>` | 把对应提醒间隔改到指定秒数（看弹窗用） |
| `--countdown <秒>` / `--snooze <秒>` / `--idle-sec <秒>` | 覆盖护眼倒计时 / 推迟时长 / 空闲阈值 |
| `--help` | 查看用法 |

## 配置

`%APPDATA%\health-reminder\config.json`（改完重启生效；主页面里的设置会即时保存）：

| 字段 | 默认 | 范围 | 说明 |
| --- | --- | --- | --- |
| `eye_enabled` / `water_enabled` / `stand_enabled` | `true` | — | 三档提醒开关 |
| `eye_interval_min` | 20 | 1–120 | 护眼间隔（分钟） |
| `eye_countdown_sec` | 20 | 1–60 | 护眼倒计时（秒） |
| `water_interval_min` | 60 | 1–240 | 喝水间隔（分钟） |
| `stand_interval_min` | 60 | 1–240 | 久坐起身间隔（分钟） |
| `snooze_min` | 5 | 1–30 | 「推迟」后再提醒（分钟） |
| `idle_reset_min` | 3 | 1–30 | 键鼠空闲多久算离开（分钟） |

## 目录结构

```
health-reminder/
├─ app/                   # 正式应用（Rust + GPUI），细节见 app/README.md
│  ├─ src/                # main / main_window / card / config / reminder / platform / assets
│  ├─ assets/             # icons/*.svg（界面线性图标）+ brand/（应用图标矢量源与产物）
│  ├─ build.rs            # 把 app.ico 编进 exe 资源
│  └─ docs/               # 截图
├─ tools/icon-gen/        # 图标生成器：icon.svg → app.ico / tray-32.rgba / 预览图
├─ docs/ROADMAP.md        # 后续增强计划
├─ spikes/                # 早期 GPUI 技术验证（gpui-demo）+ 内存 / CPU 采样脚本
├─ .github/workflows/     # GitHub Actions：构建 + 打包 exe + tag 发 Release
├─ LICENSE                # MIT
└─ README.md / README.en.md
```

## 路线图

后续增强（全屏 / 勿扰 / 锁屏延后提醒、多显示器跟随鼠标所在屏、喝水 / 久坐可选倒计时、每日统计）的方案与排期见 [docs/ROADMAP.md](docs/ROADMAP.md)。

## 致谢

- [GPUI](https://github.com/zed-industries/zed)（Zed 的 Rust 界面框架）与 `gpui_platform`
- [tray-icon](https://github.com/tauri-apps/tray-icon)（托盘图标 / 菜单）
- 界面图标为本项目自绘的线性 SVG（24×24）

## License

[MIT](LICENSE) © 2026 zhangchaojie
