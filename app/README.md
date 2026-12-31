# health-reminder（app）

正式应用：Rust + GPUI 的原生桌面健康提醒助手（Windows / macOS，托盘 / 菜单栏常驻、无 WebView）。
macOS 版与 Windows 版共用同一套 UI / 调度逻辑，平台差异集中在 `src/platform.rs`（空闲检测、开机自启、单实例锁、窗口置前、系统语言）
与 `src/main.rs` 的托盘创建方式；中英文文案集中在 `src/i18n.rs`。

![主页面](docs/zh-CN/main.png)

## 已实现的功能

- **主页面**（启动默认打开）：倒计时看板 + 设置合在一页
  - 三档提醒各一块区块：开关、**下次提醒倒计时（mm:ss，每秒刷新）** + 进度条、「重置计时」「立即提醒」；
  - 每个间隔数字框既可 −/＋ 步进（步长 1），也可**点击后直接输入**：点进去原值变蓝底白字的“选中”样式，直接打字即替换；
    回车或**点窗口里任何别处**都会确认并退出编辑，Esc 取消；超范围自动夹取；
    允许范围：护眼 1–120 分钟、护眼倒计时 1–60 秒、喝水/久坐 1–240 分钟、推迟/离开 1–30；
  - 顶部「重置全部」；底部通用区：护眼倒计时、推迟后再提醒、键鼠空闲多久算离开、开机自启、语言（自动 / 中文 / English）；「隐藏到托盘」；
  - 关掉主页面只是收回托盘（应用继续运行），托盘 / 菜单栏图标左键单击或右键菜单「打开主页面」可再打开（macOS 从 Finder 再次打开也会恢复主页面）；空闲暂停时状态行与倒计时会显示「暂停中」；
  - 屏幕工作区放不下默认 878 高度（低分辨率 / 高 DPI 缩放）时窗口自动压到工作区高度（扣掉标题栏 / 边框与留白），内容区可纵向滚动；运行中改分辨率 / 缩放后每秒检查自动适配。
- **中英双语界面**：默认跟随系统语言（Windows 看 `GetUserDefaultUILanguage`，macOS 看 `CFLocaleCopyPreferredLanguages` 第一项，
  中文系统显示中文、其它显示英文）；主页面底部可切「自动 / 中文 / English」，主页面、窗口标题、提醒卡片、托盘菜单立即生效并写入配置（切换语言不会重置倒计时）。
- **三档提醒**（同一时间只弹一张卡片，到期时间各自独立计算）
  - **护眼 20-20-20**：默认每 20 分钟，带 20 秒倒计时环，倒计时归零自动关窗；
  - **喝水**：默认每 60 分钟，右侧是圆形浅底 + 水滴线性图标；
  - **久坐起身**：默认每 60 分钟，右侧圆形浅底 + 起身小人线性图标。
- **提醒卡片**（主屏工作区右下角、396×150 无边框置顶、透明背景、不抢焦点）
  - 320ms 滑入 + 淡入；「完成 / 喝完了 / 活动完了」关窗；「推迟 N 分钟」关窗并把该提醒改到 N 分钟后（N 可配）。
- **空闲检测**：`GetLastInputInfo` 读键鼠空闲时长；超过「离开重置」阈值就暂停计时并记日志，回来（空闲归零）后重置全部计时。
- **托盘图标**（Windows 托盘 / macOS 菜单栏交互一致）：**左键单击** = 打开主页面（已开着就还原 / 提到前台，最小化也能拉回来）；**右键**弹菜单：打开主页面；立即护眼 / 喝水 / 起身（测试）；退出。
- **持久化与系统集成**：配置存 `%APPDATA%\health-reminder\config.json`（Windows）/ `~/Library/Application Support/health-reminder/config.json`（macOS）；开机自启 Windows 写 `HKCU\...\Run`，macOS 写 `~/Library/LaunchAgents/com.journeybyte.health-reminder.plist`（均无需管理员）；单实例（`instance.lock`，Windows 独占打开 / macOS 文件锁）；Windows release 版是 windows 子系统，不带黑框控制台；macOS 托盘在主线程创建（`tray-icon` 的要求），左键单击菜单栏图标直接打开主页面、右键弹菜单；应用按 Accessory 模式只驻留顶部状态栏（不占 Dock 图标、无应用菜单栏，退出走右键菜单），再次从 Finder 打开（当时没有可见窗口）也会恢复主页面。

| 主页面 | 喝水卡片 |
| --- | --- |
| ![main](docs/zh-CN/main.png) | ![water](docs/zh-CN/water-card.png) |

三类提醒卡片（喝水 / 久坐起身 / 护眼倒计时）：

![cards](docs/zh-CN/cards.png)

> 上面是中文界面截图；英文界面截图在同一目录的上一级（`docs/main.png`、`docs/cards.png`、`docs/water-card.png`），也是仓库根 README 默认引用的版本。

应用图标（`assets/brand/icon.svg`，256px 预览）：

![app-icon](docs/app-icon.png)

## 运行

```powershell
cd D:\workspace\health-reminder\app
cargo build --release
.\target\release\health-reminder.exe           # 正常启动：主页面 + 托盘图标（默认 20 / 60 / 60 分钟）
.\target\release\health-reminder.exe --hidden  # 只驻留托盘，不开主页面
```

测试用命令行（覆盖值只在本进程生效，不写回配置文件）：

| 参数 | 说明 |
| --- | --- |
| `--eye-sec <秒>` / `--water-sec <秒>` / `--stand-sec <秒>` | 把对应提醒的间隔改到指定秒数，方便看弹窗 |
| `--countdown <秒>` | 护眼倒计时时长 |
| `--snooze <秒>` | 「推迟」后再提醒的等待时长 |
| `--idle-sec <秒>` | 键鼠空闲多久算“离开” |
| `--hidden` | 启动只驻留托盘（不开主页面） |
| `--autostart` | 开机自启启动时系统会带的参数（等同 `--hidden`，不再弹主页面） |
| `--lang zh\|en\|auto` | 本次进程临时指定界面语言（不写回配置）；`auto` 跟随系统语言 |
| `--log <文件>` | 日志路径（默认 `%TEMP%\health-reminder.log`） |

例：每 6 秒弹一次护眼、倒计时 4 秒

```powershell
.\target\release\health-reminder.exe --eye-sec 6 --countdown 4 --idle-sec 3600
```

## 代码结构

```
app/
├─ build.rs          构建脚本：把 assets/brand/app.ico 编进 exe 资源（任务栏 / 资源管理器图标）
├─ assets/
│  ├─ icons/         UI 线性图标（单色 SVG，编译期内嵌）：eye / droplet / stand
│  └─ brand/         主图标：icon.svg（矢量源）+ app.ico + app.icns + tray-32.rgba + tray-22.rgba（由 tools/icon-gen 生成）
├─ docs/             截图与图标预览（默认英文界面；zh-CN/ 下是中文界面）
└─ src/
   ├─ main.rs        入口：日志、单实例、托盘线程、消息循环、每秒 tick 的调度器、打开卡片 / 主页面、托盘多语言
   ├─ main_window.rs 主页面 MainView：三档倒计时看板 + 数字输入框 + 步进器 + 开关 + 重置/立即提醒 + 语言切换
   ├─ assets.rs      GPUI AssetSource：把 icons/*.svg 内嵌给 svg() 元素用
   ├─ config.rs      Config（serde JSON）、加载/保存/夹取范围、命令行调试覆盖字段、语言选项
   ├─ i18n.rs        中英文文案表（Texts / ZH / EN）、Language（auto/zh/en）与 Lang（zh/en）、snooze_button 等动态文案
   ├─ reminder.rs    Kind（Eye/Water/Stand）：按语言取文案，以及配色、图标路径、间隔、开关
   ├─ card.rs        提醒卡片视图：倒计时环（canvas 圆弧）、线性图标、滑入动画、完成/推迟
   └─ platform.rs    平台差异：Windows（Win32 空闲检测、注册表自启、独占锁、HWND 置前）+ macOS（CoreGraphics 空闲检测、LaunchAgent 自启、文件锁、系统语言）+ 系统语言检测
```

### 图标怎么改

1. 改 `assets/icons/*.svg`（24×24、单色描边，颜色由代码 `.text_color(accent)` 决定）——改完重新编译即可；
2. 改 `assets/brand/icon.svg` 后，在 `tools/icon-gen` 下 `cargo run --release`，会重新生成
   `app.ico`（9 个尺寸，给 exe 资源）、`app.icns`（11 个条目 16–1024，macOS 应用图标）、`tray-32.rgba` / `tray-22.rgba`（Windows / macOS 托盘图标）和 `docs/app-icon.png`（预览）。

## 调度与状态机（main.rs）

- `AppState { config, next_due: [Instant; 3], popup: Option<Kind>, popup_since, main_open, idle_paused }` 用 `Rc<RefCell<_>>` 在调度器、卡片、主页面之间共享（都在 UI 线程）。
- 调度器任务每 1 秒 tick 一次：
  1. `idle_secs() >= idle_reset` → 进入 `idle_paused`，不计时；
  2. 空闲恢复 → `idle_paused = false`，`reschedule_all()`（三类重置为「现在 + 间隔」）；
  3. 否则若无卡片开着且有到期的提醒 → `open_popup(kind)` 并弹卡片。
- **卡片显示期间所有倒计时暂停**：`open_popup` 只记 `popup = Some(kind)` 和打开时刻 `popup_since`，不动 `next_due`；
  主页面该档显示“提醒中…”，其它两档显示“暂停中”，剩余时间按 `popup_since` 冻结。
  关闭时（`close_popup(kind)`）：其它两档的 `next_due` 顺延“卡片开着的时长”（暂停期不流逝）；
  本档「完成」/ 护眼倒计时归零 → 从关闭这一刻起重新计一个完整间隔，「推迟」→ 改为 snooze 分钟后。
- 主页面 `MainView` 持有同一份 `AppState`：每秒 `cx.notify()` 重绘，直接从 `next_due` 算剩余时间 / 进度条；「重置计时」= `next_due[kind] = now + 间隔`，「重置全部」= `reschedule_all()`，「立即提醒」与托盘测试项共用 `open_popup` + `open_reminder`。
- 任何设置改动（步进、数字输入确认、开关）都会 `apply_config`（重排全部计时）+ 写 `config.json` + 记 `settings_saved`。
  **例外：切换语言**只更新 `config.language` + 写配置，不重排计时（走 `AppState::set_language` + 主页面 `set_language`）。
- 语言：启动时 `Config::lang()` = `--lang` 调试覆盖 > `config.language`（`auto` 时调用 `platform::system_language()`）；
  主页面点选后立即重绘、更新窗口标题、通知托盘重建菜单（Windows 通过 `async_channel<Lang>` 发给托盘线程，macOS 直接 `set_menu`）。
- 托盘线程通过 `async_channel` 发 `Msg::{Trigger(Kind), OpenMain, Quit}`；托盘线程消息泵用 `PeekMessage` 非阻塞轮询（25ms），顺便消费语言切换命令。
- 数字框编辑：点框进入编辑（`editing = Some(field)`、缓冲清空 → 原值显示为蓝底白字“选中”），打字替换、退格删除；
  回车 / Esc 走按键处理；**点窗口任何其它地方** 靠根节点的 `on_mouse_down` 先 `commit_edit` 再让点击继续生效。

## 日志节点（默认 `%TEMP%\health-reminder.log`，行首是距进程启动的秒数）

`process_start`（含生效配置与 `lang=配置(生效)`）/ `tray_ready` / `tray_left_click` / `gpui_app_launching` / `app_reopen` / `main_opened size=` / `main_refit size=` / `main_closed` / `main_state_stale_reset` / `main_brought_to_front ok=` /
`interval_elapsed kind=` / `popup_opened kind=` / `popup_closed kind= reason=done|snooze|countdown_finished` /
`manual_trigger kind=` / `timers_reset kind=eye|water|stand|all` / `idle_paused idle_secs=` / `idle_resumed idle_secs= reset_all` /
`settings_saved change=` / `language_set language= effective=` / `tray_language lang=` / `autostart_set enabled= ok=` / `another_instance_running exit` / `quit_requested`

## 已验证

- 主页面布局截图（上表）：三档倒计时 `mm:ss` 每秒刷新、进度条比例正确，底栏完整；
- 对主窗口「护眼-重置计时」发点击消息 → 日志恰好多出一条 `timers_reset kind=eye next_in=999s`（一次点击只重置一次）；
- 之前几轮验证过：三档提醒依次到期 / 护眼倒计时自动关窗 / 喝水卡弹出；空闲暂停与恢复重置；单实例拦截；
  配置文件加载生效（禁用的提醒不弹）；加水卡与护眼卡外观。

未做自动化验证（需要手动点一下）：开机自启真实写注册表（不过实测用户点过开关后注册表 Run 项已写入、`process_start autostart=true`）。

数字框输入和 −/+ 步进已用消息模拟验证：点数字框 → 蓝框 + 原值变蓝底白字“选中” → 发 `WM_KEYDOWN` 数字 5 →
点窗口空白处 → 自动确认：日志 `settings_saved change=eye_interval_min=5`；再点框打 9 发 Esc → 恢复 5、无新日志。

「提醒期间倒计时暂停」已用 `--eye-sec 8` 验证：卡片弹出时主页面护眼显示“提醒中…”、喝水/久坐显示“暂停中”，等 2.6s 不变；
点卡片「完成」→ 护眼立即从 00:08（这里用 dev 覆盖 8s）重新倒数，喝水/久坐恢复倒数（暂停期间没流逝）。

托盘左键已用消息模拟验证（`--hidden` 启动后给托盘隐藏窗口发 `WM_LBUTTONUP`）：全隐藏时单击 → `main_opened`；
已开着再点 → `main_brought_to_front ok=true` 且窗口切到前台；关掉主窗口再点 → 重新打开；最小化后点 → 还原并置前。

语言切换已用消息模拟验证：`--lang en` 启动显示英文（日志 `process_start ... lang=auto(en)`）；点「语言」里的「中文」→ 日志
`language_set language=zh effective=zh`、`tray_language lang=zh`，主页面与窗口标题立即变中文，`config.json` 写入 `"language": "zh"`，
且没有任何 `timers_reset`（倒计时不被重置）；中文 / 英文截图就是新界面（`docs/` 英文、`docs/zh-CN/` 中文）。

提醒卡片窗口会去掉 `WS_CAPTION` 样式（`platform::strip_popup_frame`）：GPUI 的 PopUp 窗口带着标题栏样式，
Windows 11 会给这种窗口顶边画一条 1px 高亮线（露在圆角卡片外面）；去掉后把窗口收缩回原客户区，视觉位置不变。

## 已知限制 / 待办

- 数字输入只支持数字（最多 3 位），没有文本光标 / 粘贴；输入框正在编辑时点其它地方会直接按“确认”处理（要放弃请按 Esc）；
- 任何设置改动都会重置三类计时（简单直接，后续可只重排被改的那一类）；切换语言不会重置计时；
- 界面文案只支持中文 / English 两种（系统语言是其它语种时显示英文）；
- 没有全屏 / 勿扰时段 / 锁屏判断；固定主屏右下角弹出；
- macOS 菜单栏左键单击展开主页面、Dock reopen 回调只做过交叉类型检查（Windows 上 `cargo check --target aarch64-apple-darwin`），未在 macOS 真机验证；
- 托盘图标只用了单尺寸（32px / macOS 22px，多尺寸 ico 只嵌在 exe 资源里）；无每日统计、无安装包 / 自动更新。
