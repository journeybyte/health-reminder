# 架构（ARCHITECTURE）

本文件记录跨模块的分层、线程与数据流、状态机约定；模块职责与复用规则见 `docs/COMPONENT.md`，仓库目录结构见 `docs/PROJECT.md`。

## 1. 进程、线程与消息通道

| 部分 | 所在线程 | 说明 |
| --- | --- | --- |
| GPUI 应用（窗口、视图、调度器、托盘消息消费） | UI 主线程 | `application().with_assets(assets::Assets).with_quit_mode(QuitMode::Explicit).run(...)`；`QuitMode::Explicit` 保证关掉最后一个窗口进程也不退出；macOS 另设 `with_windowing(WindowingRequest::Headless)`（等价 `ActivationPolicy::Accessory`：无 Dock 图标、无应用菜单栏，只驻留顶部状态栏）并注册 `on_reopen` 回调（见第 3 节） |
| 托盘图标 + 菜单事件（Windows） | 独立 `tray` 线程 | `tray-icon` 在 Windows 要求线程消息循环：`PeekMessageW` 非阻塞轮询（25ms）+ `TranslateMessage` / `DispatchMessageW` |
| 托盘图标（macOS） | UI 主线程 | `tray-icon` 要求主线程创建，句柄存 `thread_local! MAC_TRAY`；左键单击菜单栏图标 = 打开主页面，右键（含 Control+单击）弹菜单 |

- 托盘 → UI：`async_channel::unbounded::<Msg>()`，`Msg::{ Trigger(Kind), OpenMain, Quit }`；Windows / macOS 左键单击托盘 / 菜单栏图标都发 `Msg::OpenMain`（`TrayIconEvent::Click` Left + Up，构建时统一 `with_menu_on_left_click(false)` 关掉左键弹菜单），右键走菜单
- 语言切换：Windows 用第二条 `async_channel::<Lang>`（`AppState::tray_lang_tx`）通知托盘线程重建菜单并更新 tooltip；macOS 直接操作 `MAC_TRAY`
- 定时：调度器是 GPUI 任务（`cx.spawn` + `background_executor().timer(1s)`）；主页面与护眼卡片各有 1 秒重绘 / 倒计时任务，实体释放后任务自然退出

## 2. 共享状态与调度状态机

`AppState`（`app/src/main.rs`）是全应用共享状态：`config`、`next_due: [Instant; 3]`（下标 `Kind::index()`）、`popup: Option<Kind>`、`popup_since`、`main_open`、`main_hwnd` / `main_window`、`idle_paused`（Windows 另有 `tray_lang_tx`）。所有视图共享 `Rc<RefCell<AppState>>`，只在 UI 线程读写。

调度器每个 tick（1 秒）按固定顺序判定：

1. `platform::idle_secs() >= config.idle_reset_secs()`：空闲超阈值 → `idle_paused = true`（暂停全部计时，只记一次 `idle_paused`）
2. 空闲恢复（`idle_paused == true` 且空闲低于阈值）→ `idle_paused = false`，`reschedule_all()`（三类都重置为「现在 + 各自间隔」）
3. 否则且 `popup.is_none()` → 取 `ALL_KINDS` 中第一个 `enabled` 且 `now >= next_due[index]` 的提醒 → `open_popup(kind)` + `open_reminder(cx, kind, state)`

**卡片打开期间倒计时暂停**（`AppState` 方法即契约）：

| 方法 | 行为 |
| --- | --- |
| `open_popup(kind)` | 置 `popup = Some(kind)`、`popup_since = now`；**不改 `next_due`** |
| `close_popup(kind)` | 清 `popup` / `popup_since`，返回卡片打开时长；把**其它两档**的 `next_due` 顺延相同时长（本档由调用方设置） |
| 关闭原因 | 「完成」/ 护眼倒计时归零 → 本档 `next_due = now + interval`；「推迟」→ 本档 `next_due = now + snooze` |
| `reschedule_all()` | 三类 `next_due = now + interval`；卡片开着时把 `popup_since` 挪到现在 |
| `apply_config(config)` | 换配置 + `reschedule_all()`（任何设置改动都会重置三类计时） |
| `set_language(language)` | 只改语言（清 `dev_lang`），**不重排计时**；主页面语言切换走这条路径 |

- 同一时间只开一张卡片：到期判定与托盘 `Msg::Trigger` 都先检查 `popup_open()`
- `open_reminder` 找不到可用显示器时撤销 `popup` 并把该档推到下一个间隔（`popup_skipped reason=no_display`），避免每秒重试
- 一次 tick 只取一个到期项；`ALL_KINDS` 顺序固定为 Eye → Water → Stand

## 3. 窗口与提醒卡片

- 主窗口（`MainView`，`app/src/main_window.rs`）：默认 480×878、居中、不可缩放、可最小化；打开时按显示器可用工作区（`display.visible_bounds()`，已扣任务栏 / Dock）压缩尺寸——高度不够时压到工作区高度（`fit_main_window_size`：扣掉 `WINDOW_FRAME_ALLOWANCE = 40` 的标题栏/边框预留与 `SCREEN_EDGE_GAP = 8` 留白），内容区用 `overflow_y_scroll` 纵向滚动；主页面每秒刷新时调用 `fit_main_window_to_display` 重新适配，运行中改分辨率 / 缩放后也能自动收回；关闭即隐藏到托盘（窗口 `on_release` 复位 `main_open` / `main_hwnd` / `main_window` 并记 `main_closed`）
- `open_main`：先用 `live_main_window` 校验（`main_open == true` 且 `main_window` 句柄仍在 `cx.windows()` 里）——`main_open` 可能因窗口被系统直接关掉 / 创建失败 / 实体释放回调晚到而来不及复位，校验不过就复位过期状态（记 `main_state_stale_reset`）后按新建窗口继续；有效则还原 / 置前：Windows `platform::bring_to_front(hwnd)`（`SetForegroundWindow`，失败用 `SwitchToThisWindow` 兜底）；macOS `cx.activate(true)` + `window.activate_window()`
- `open_main` 新建窗口时 macOS 先 `cx.activate(true)` 再 `cx.open_window`（Accessory 模式下 app 不在前台时新窗口不会成为 key window）；macOS 的 `on_reopen`（再次从 Finder 打开且无可见窗口）也走 `open_main`（记 `app_reopen`）
- 提醒卡片（`ReminderCard`，`app/src/card.rs`）：396×150、`WindowKind::PopUp`、透明背景、`focus: false`、不可移动 / 缩放 / 最小化；固定弹在主屏可用工作区右下角（`display.visible_bounds()` 贴边 + `SCREEN_MARGIN = 24`，工作区已扣掉任务栏 / Dock，不依赖固定的任务栏高度）；320ms 滑入淡入动画
- Windows 下卡片创建时调用 `platform::strip_popup_frame` 去掉 `WS_CAPTION | WS_THICKFRAME` 并收缩回原客户区，消除 Windows 11 在无边框圆角卡片上方画出的 1px 高亮线
- 只有护眼卡片带倒计时环（`Kind::is_countdown()`）：每秒减 1，归零按「完成」处理并自动 `remove_window`（日志 `reason=countdown_finished`）

## 4. 平台抽象边界

- `app/src/platform.rs` 对外导出：`acquire_single_instance`（跨平台）、`idle_secs`、`autostart_enabled`、`set_autostart`、`window_hwnd`、`strip_popup_frame`、`system_language`（Windows / macOS 同名实现），以及仅 Windows 的 `bring_to_front`（macOS 的主窗口置前在 `main.rs` 中用 GPUI `activate_window()` 完成）
- Windows 实现（`windows_impl`）：`GetLastInputInfo`、`HKCU\...\Run` 注册表、`share_mode(0)` 独占锁、`GetForegroundWindow` 等 Win32 调用；macOS 实现（`macos_impl`）：CoreGraphics `CGEventSourceSecondsSinceLastEventType`、LaunchAgent plist、`File::try_lock`、CoreFoundation 首选语言；`window_hwnd` / `strip_popup_frame` 在 macOS 为空实现
- 其它平台仅保留 `system_language()` 的 `LANG` 回退（不发布）
- `app/build.rs`：`winresource` 只在 Windows 构建依赖中，引用处用 `#[cfg(windows)]` 编译期裁掉；嵌图标失败只输出 `cargo:warning`，不中断构建

## 5. 国际化与配置优先级

- 配置值 `Language::{Auto, Zh, En}`（serde 小写）经 `resolve()` 得到实际 `Lang::{Zh, En}`；`Auto` 调 `platform::system_language()`（中文系统 → Zh，其它 → En）
- 生效语言优先级：`--lang` 调试覆盖（`dev_lang`）> `config.language`；主页面切换语言会清掉 `dev_lang` 并写配置
- 界面文案统一从 `Lang::t() -> &'static Texts` 取；`ZH` / `EN` 两份常量的字段由 `Texts` 结构体约束，漏翻译编译失败
- 界面重绘靠主动 `cx.notify()`：调度器改 `AppState` 后由主页面 / 卡片的 1 秒任务刷新，设置与语言切换当场 `notify`

## 6. 示例

**正例：卡片关闭时统一走 `AppState::close_popup`**

```rust
s.close_popup(self.kind);                               // 其它两档顺延卡片打开时长
s.next_due[self.kind.index()] = Instant::now() + ...;   // 本档按关闭原因重排
```

**反例：在卡片 / 主页面里直接改 `next_due` 而不调用 `close_popup`，或绕过 `AppState` 缓存自己的计时副本** —— 其它两档在暂停期间会继续流逝，主页面与调度器看到的到期时间也会不一致。

**反例：把 `#[cfg(windows)]` 的 Win32 调用写进 `card.rs` / `main_window.rs`** —— 平台差异必须收敛到 `platform.rs`（以及 `main.rs` 中托盘创建这类必须分平台的最小分支）。

## 7. 检查清单

- [ ] 跨模块改状态：只通过 `AppState` 方法修改 `next_due` / `popup` / `idle_paused`
- [ ] 卡片开 / 关路径成对：每次 `open_popup` 都有对应的 `close_popup`
- [ ] 新增平台能力：`platform.rs` 同时补 Windows 与 macOS 实现并导出同名函数
- [ ] Windows 专用代码放在 `#[cfg(windows)]` 下，确认 macOS 目标可编译
- [ ] 判断改动是否应重置计时：是 → `apply_config`；否（如语言）→ 单独路径
- [ ] 架构变化同步本文件，模块职责变化同步 `docs/COMPONENT.md`
