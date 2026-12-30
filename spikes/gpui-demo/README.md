# gpui-demo — GPUI 路线技术验证

用 [GPUI](https://gpui.rs)（Zed 的 GPU 渲染 UI 框架，`gpui 0.3`）写的健康提醒最小闭环，用来验证“托盘常驻 + 定时提醒 + 右下角护眼卡片”这条路线的交互效果和资源占用。

![护眼卡片截图](docs/screenshot.png)

## 这个 demo 做了什么

- **托盘常驻**：`tray-icon` 在独立线程创建托盘图标并维持 Win32 消息循环；右键菜单有「立即护眼（测试）」和「退出」。
- **定时提醒**：默认每 20 分钟触发一次（`--interval` 可调，方便测试），触发后：
  - 屏幕右下角弹出一张 396×150 的无边框置顶小窗（`WindowKind::PopUp`、透明背景、不抢焦点）；
  - 卡片 320ms 滑入 + 淡入；
  - 右侧 20 秒倒计时环（canvas 画弧 + 中间剩余秒数），每秒刷新一次；
  - 按钮：「完成」直接关窗；「推迟 5 分钟」关窗后 5 分钟再弹；
  - 倒计时归零自动关窗。
- **逐秒日志**：写入 `%TEMP%\gpui-demo.log`（可用 `--log` 改），行首为“距进程启动的秒数”，便于统计冷启动耗时。

## 运行

要求：Windows 10/11、Rust stable（edition 2024）、MSVC Build Tools。

```powershell
cd D:\workspace\health-reminder\spikes\gpui-demo
cargo build --release

# 默认：20 分钟提醒一次 / 20 秒倒计时 / 推迟 5 分钟
.\target\release\gpui-demo.exe

# 测试用：每 8 秒弹一次，观察动效和按钮
.\target\release\gpui-demo.exe --interval 8
```

| 参数 | 默认 | 说明 |
| --- | --- | --- |
| `--interval <秒>` | 1200 | 多久提醒一次 |
| `--countdown <秒>` | 20 | 倒计时环时长 |
| `--snooze <秒>` | 300 | 点「推迟 5 分钟」后多久再提醒 |
| `--log <路径>` | `%TEMP%\gpui-demo.log` | 日志文件 |

> 说明：demo 是 console 子系统，从终端启动会带一个控制台窗口；正式版应改用 `windows_subsystem = "windows"` 并只写日志文件。

## 测量

```powershell
# 终端 1：启动 demo（长间隔，测空闲态）
.\target\release\gpui-demo.exe --interval 1200

# 终端 2：采样 10 秒，输出内存 / CPU 并打印日志关键行
D:\workspace\health-reminder\spikes\bench\measure.ps1 -ProcessName gpui-demo -DurationSec 10
```

## 本机实测（2026-12-30，Release 构建，Windows 11，2560×1440 @150%）

| 指标 | 数值 | 说明 |
| --- | --- | --- |
| `process_start → tray_ready` | **21–25 ms** | 进程内打点，不含 OS 创建进程的开销 |
| `process_start → gpui_app_launching` | ≈ 0.10 s | GPUI 平台初始化完成 |
| 空闲 WorkingSet | **39.8 MB** | 仅托盘、无窗口，10 s 采样均值（稳定不波动） |
| 空闲 Private | 43.6 MB | 同上 |
| 空闲 CPU | 0.005% | 10.3 s 采样，基本为 0 |
| 空闲线程 / 句柄 | 10 / 248 | |
| 弹窗打开时 WorkingSet | 65.7 MB（峰值 68.2） | 窗口打开 + 倒计时期间，8 s 采样 |
| 弹窗打开时 Private | 63.3 MB（峰值 65.8） | |
| 弹窗打开时 CPU | 0.054% | 每秒刷新一次倒计时 |
| 弹窗关闭后 WorkingSet | ≈ 59.8 MB | 未回落到空闲水位（约为 Private 57 MB） |
| release exe 体积 | 12.5 MB | `strip = true` |

`cargo build --release` 首次（含依赖）约 2 分钟，之后增量构建几秒。

## 验证结论与踩坑记录

1. **整条链路跑通**：托盘菜单能触发弹窗；定时器 5 s 到点弹出；倒计时结束自动关窗；关窗后进程继续常驻，下一轮照常弹出。中文排版、圆角卡片、阴影、透明窗口、倒计时环都正常渲染。
2. **踩坑：GPUI 默认会在最后一个窗口关闭时退出进程**（Windows / Linux）。托盘应用必须用 `application().with_quit_mode(gpui::QuitMode::Explicit)`，否则第一张卡片一关，整个 app 就没了。
3. **托盘与 GPUI 主线程解耦**：托盘线程跑自己的 Win32 消息泵，菜单/倒计时通过 `async_channel` 把消息送进 GPUI 的异步任务；`tray_ready` 只花了 ~21 ms。
4. **内存比预期高**：GPUI 常驻（无任何窗口）就是 ~40 MB WorkingSet，弹窗时 ~66 MB，关窗后仍有 ~60 MB 未释放。它并不是 10–30 MB 那一档的“极致轻量”，如果“空闲 < 20 MB”是硬指标，GPUI 达不到（下一步可以再对比 Rust + Direct2D 自绘，如 Velt 的路线）。
5. **“外层还有一层边”问题（已修）**：第一版为了让 `shadow_lg()` 有地方画，窗口比卡片大一圈（外层 padding 10px）——这块区域叠上了卡片投影 + Windows 顶层窗口的 DWM 投影/边框，在浅色背景上看起来像“卡片外面又套了一个白框”。修复：**窗口尺寸 = 卡片尺寸**，去掉外层 padding 和 `shadow_lg()`，只保留卡片圆角 + 系统窗口投影（贴着卡片边界的一圈柔和阴影）。顺带把副标题缩成一行，避免“一下”掉到第二行。

## 已知限制（demo 范围内刻意没做）

- 没有空闲检测（锁屏 / 长时间无键鼠操作的重置逻辑）。
- 没有全屏、会议、勿扰时段判断；没有多显示器选择（固定主屏右下角）。
- 没有设置页、配置持久化、开机自启、单实例。
- 没有喝水 / 久坐两类提醒，只做了护眼（20-20-20）这一条链路。
- 托盘图标是代码画的 32×32 简单图案，没有做 DPI 多尺寸适配。

## 代码结构

```
gpui-demo/
├─ src/main.rs        # 全部逻辑（~550 行）：托盘线程、定时任务、护眼卡片视图、倒计时环
├─ docs/screenshot.png
├─ Cargo.toml
└─ README.md
```

## 许可

当前仅用于技术验证，项目正式开源时再定协议（MIT / Apache-2.0 候选）。
