# 后续增强计划（Roadmap）

当前基线：v0.1 —— 三档提醒（护眼 20-20-20 / 喝水 / 久坐起身）、主页面（实时倒计时、重置、自定义数字输入）、
托盘常驻（Windows 左键开主页面 / 右键菜单；macOS 菜单栏图标弹菜单）、右下角提醒卡片、空闲检测、单实例、开机自启、配置持久化。
平台：Windows 10/11 x64 + macOS（Apple Silicon + Intel 通用版；CI 默认 ad-hoc 签名，配置 Apple Developer secrets 后自动 Developer ID 签名 + 公证）。

> 平台相关能力（窗口定位、空闲检测、全屏 / 锁屏判断等）在 `app/src/platform.rs` 里分 Windows / macOS 两套实现，新增增强项时两边都要考虑；下面方案以 Windows 的 Win32 API 为例描述。

下面 4 项增强按优先级排序，每项都给出：目标 → 方案设计 → 要改的文件 → 边界与风险 → 验收标准 → 预估工作量。

| 优先级 | 增强项 | 预估 | 依赖 |
| --- | --- | --- | --- |
| P1 | 多显示器：跟随鼠标所在屏弹出 | 0.5–1 天 | 无 |
| P1 | 全屏 / 勿扰 / 锁屏时延后提醒 | 1 天 | 无 |
| P2 | 喝水 / 久坐卡片可选倒计时 | 0.5 天 | 无 |
| P2 | 每日统计 | 1–1.5 天 | 无 |

建议里程碑：**v0.2** = 多显示器 + 全屏/锁屏延后（体验补齐）；**v0.3** = 喝水/久坐倒计时 + 每日统计。

---

## P1-1 多显示器：跟随鼠标所在屏弹出

**现状**：`open_reminder()` 固定用 `cx.primary_display()`，卡片永远弹在主屏右下角。

**目标**：卡片弹在「鼠标当前所在显示器」的右下角（任务栏上方）；鼠标不在任何屏上（异常）时回退主屏。

**方案**

1. `platform.rs` 新增：
   - `cursor_pos() -> Option<(i32, i32)>`：`GetCursorPos`；
   - `monitor_work_area_at(x, y) -> Option<MonitorInfo>`：`MonitorFromPoint(MONITOR_DEFAULTTONEAREST)` +
     `GetMonitorInfoW` 取 `rcWork`（与 GPUI 的 `display.visible_bounds()` 同源）；
   - 取该显示器的 DPI：`GetDpiForMonitor`（或 `SHCore`），物理 px → 逻辑 px 换算用。
2. `open_reminder()` 里：
   - 拿到鼠标物理坐标 → 找 `cx.displays()` 中 bounds 覆盖该点（换算成 GPUI 逻辑坐标）的 display 作为 `display_id`；
   - 卡片 `origin` 改成 `rcWork.bottom_right() - (卡片宽 + margin, 卡片高 + margin)`（逻辑坐标）；
     卡片已改用 `display.visible_bounds()` 贴工作区右下角（任务栏在左 / 上 / 自动隐藏也能贴边），
     这里主要是多屏时选对鼠标所在的显示器；
3. 注意：不同显示器 DPI 不同（如 150% + 100%），GPUI 的 `display.bounds()` 是逻辑坐标；用 `display.scale_factor()`
   （或对应 Win32 DPI）换算后再比较。窗口大小 `396×150` 是逻辑值，到各屏会自动按该屏 DPI 缩放。

**要改**：`app/src/platform.rs`、`app/src/main.rs`（`open_reminder`）。

**风险**：混合 DPI 坐标空间；`display_id` 传错会弹到别的屏；显示器热插拔后 `cx.displays()` 缓存。

**验收**

- [ ] 双屏时：鼠标在屏 A → 卡片弹在屏 A 右下角；鼠标在屏 B → 弹在屏 B 右下角；
- [ ] 任务栏藏在各方向 / 自动隐藏时卡片不被遮挡、不压任务栏；
- [ ] 拔掉副屏后不报错，回退主屏；
- [ ] 单屏时行为与现在一致。

---

## P1-2 全屏 / 勿扰 / 锁屏时延后提醒

**现状**：到期直接弹卡片，全屏打游戏、看视频、开会投屏、锁屏时也会弹。

**目标**：处于全屏应用 / 演示模式 / 锁屏时，**不弹卡片，记为「延后」**；状态解除后 1 秒内补弹（或按配置丢弃本次）。

**检测设计**（都放 `platform.rs`，每 tick 最多查一次）

| 场景 | 判定方式 |
| --- | --- |
| 全屏应用 / 游戏 / 全屏视频 | `SHQueryUserNotificationState()` 返回 `QUNS_BUSY` / `QUNS_RUNNING_D3D_FULL_SCREEN` / `QUNS_PRESENTATION_MODE`（Win32 官方 API）；兜底：前台窗口 `GetForegroundWindow()` 的窗口矩形覆盖所在显示器整个 `rcMonitor`，且类名不是 `Progman`/`WorkerW`/`Shell_TrayWnd` |
| 锁屏 / 登录界面 | `OpenInputDesktop` + `GetUserObjectInformation(UOI_NAME)` 得到的桌面名是 `Winlogon`；或前台窗口类名为 `LockApp` / `LogonUI` |
| 勿扰（Focus Assist） | 官方没有稳定读接口（WNF 私有状态）——**暂不接入**；用「全屏 / 演示模式」近似覆盖。以后可加实验性开关 |

**状态机 / 行为**

1. 到期的 tick 里：先 `platform::defer_reason()`：
   - 返回 `None` → 正常 `open_popup` + 弹卡片；
   - 返回 `Some(reason)`（`fullscreen` / `locked`）→ **不 open_popup、不动 next_due**（保持到期）；
     记 `popup_deferred kind=eye reason=fullscreen`（同一档只记一次，避免每秒刷日志）；
2. 主页面：该档该弹但被延后时显示状态文案「延后中（全屏）」/「延后中（锁屏）」；
3. 状态解除后的下一个 tick（≤1s）自然会走正常弹出分支（到期的仍是它）；
4. 配置（`config.rs` + 主页面通用区 toggle）：`defer_in_fullscreen`（默认 `true`）、`defer_when_locked`（默认 `true`）；
5. 与空闲暂停 / 卡片暂停的互斥：卡片暂停期间（`popup.is_some()`）本来就不检查到期，不冲突；`idle_paused` 优先级仍然最高。

**要改**：`app/src/platform.rs`（检测函数）、`app/src/main.rs`（tick 判定 + 日志 + 状态字段 `deferred: Option<Kind>`）、
`app/src/main_window.rs`（文案「延后中」）、`app/src/config.rs`（2 个开关）、`app/README.md`。

**风险**：`SHQueryUserNotificationState` 在部分精简系统不可用（要 `.ok()` 兜底为 None）；「伪全屏」网页/无边框窗口
是否算全屏以 `QUNS_*` 为准；勿扰模式读不到要说清（不夸大）。

**验收**

- [ ] 开一个无边框全屏窗口（PowerShell 可造）→ 到期不弹，主页面显示「延后中（全屏）」，日志 `popup_deferred`；
- [ ] 关掉全屏窗口 → 1 秒内卡片弹出；
- [ ] 锁屏（Win+L / `LockWorkStation`）→ 不弹，解除后补弹；
- [ ] 关掉开关后全屏也照常弹；
- [ ] 延后期间不刷日志（每档一次）。

---

## P2-1 喝水 / 久坐卡片可选倒计时

**现状**：只有护眼卡带倒计时环（`eye_countdown_sec`，倒计时归零自动关窗）；喝水/久坐卡右侧是图标，不会自动关。

**目标**：喝水、久坐也能各自配置一个倒计时时长（例如「起身活动 60 秒」「慢慢喝一杯水 30 秒」），
**0 = 关闭（保持现状）**；开启后右侧显示倒计时环，归零自动关窗（等同「完成」）。

**方案**

1. `config.rs` 增加 `water_countdown_sec: u32`、`stand_countdown_sec: u32`（默认 `0`，范围 `0–300`，
   `sanitized()` 里 clamp）；主页面通用区加两行步进器「喝水倒计时」「起身倒计时」（秒，步长 5，0=关）。
2. `reminder.rs`：把「只有 Eye 有倒计时」泛化成 `Kind::countdown_secs(&Config) -> u32`：
   - Eye → `cfg.eye_countdown()`（兼容 `--countdown` 调试覆盖）
   - Water → `cfg.water_countdown_sec`；Stand → `cfg.stand_countdown_sec`
3. `card.rs`：`ReminderCard` 的倒计时 ticking 逻辑改为 `if countdown > 0`（不再判断 `kind.is_countdown()`）；
   每秒 -1、归零走现有的 `close_popup + next_due = now + interval + remove_window` 路径（日志 `reason=countdown_finished`）；
   右侧视觉：`countdown > 0` 画倒计时环，否则画图标。
4. 护眼的 `--countdown` 调试参数不变。

**要改**：`app/src/config.rs`、`app/src/reminder.rs`、`app/src/card.rs`、`app/src/main_window.rs`、`app/README.md`。

**验收**

- [ ] 喝水倒计时设 10 秒 → 喝水卡右侧 10→0 环，归零自动关，日志 `reason=countdown_finished`；
- [ ] 设为 0 → 行为同现在（无环、不自动关）；
- [ ] 久坐同上；配置持久化、重启保留。

---

## P2-2 每日统计

**现状**：没有统计；弹了几次、完成几次都只在日志里。

**目标**：按天记录每档提醒的「弹出 / 完成 / 推迟 / 自动关闭」次数；主页面展示今日概览；跨天自动清零；落盘持久化。

**方案**

1. 存储：`%APPDATA%\health-reminder\stats.json`，保留最近 30 天：

   ```json
   {
     "version": 1,
     "days": {
       "2026-12-31": {
         "eye":   { "shown": 4, "done": 3, "snoozed": 1, "auto": 0 },
         "water": { "shown": 2, "done": 1, "snoozed": 0, "auto": 1 },
         "stand": { "shown": 2, "done": 2, "snoozed": 0, "auto": 0 }
       }
     }
   }
   ```

   - 日期用本地日期（Win32 `GetLocalTime` 拼 `YYYY-MM-DD`，不引新依赖）；
   - 新增 `app/src/stats.rs`：`Stats { days: BTreeMap<String, DayCounts> }`，`load/save/prune(30 天)`，
     `record(kind, StatEvent::{Shown, Done, Snoozed, Auto})`；写入策略：事件发生即整文件覆盖写（事件很少，够用）。
2. 打点位置（全部已有日志点，顺手加一行 `stats.record`）：
   - 卡片弹出成功（`popup_opened` 处）→ `Shown`
   - `close_with_reason("done")` → `Done`
   - `handle_snooze` → `Snoozed`
   - 护眼倒计时归零自动关 → `Auto`
3. UI：主页面底部（footer 上）加一行「今日：护眼 3/4 · 喝水 1/1 · 起身 2/2」或每档区块右上角小字
   `今日完成 3 次`；打开主页面时读 stats，事件后 `cx.notify()`。
4. 跨天：`record` 时如果 `today != 当前日期` → 新开 key（旧数据自然留在 `days` 里，`prune` 裁掉 30 天前）。

**要改**：新增 `app/src/stats.rs`；`app/src/main.rs`（AppState 持 stats，事件点打点）、`app/src/card.rs`（关闭处打点）、
`app/src/main_window.rs`（展示）、`app/README.md`。

**风险**：文件写失败要 `log` 不 panic；时区/跨零点边界（以本地日期为准）；别让统计写盘拖慢关闭卡片。

**验收**

- [ ] 触发一次护眼 → 完成 → `stats.json` 里 `eye.shown+1, done+1`，主页面今日行同步 +1；
- [ ] 推迟 / 倒计时自动关分别计到 `snoozed` / `auto`；
- [ ] 重启后数据还在；改系统日期跨天 → 新一天从 0 开始；
- [ ] 30 天前的记录被裁掉。

---

## 其他 backlog（未排期）

- 托盘图标多尺寸（当前 32px 单尺寸；exe 图标已是 9 尺寸）与自定义图标
- 安装包（Inno Setup / MSI）与自动更新
- 勿扰（Focus Assist）状态读取（实验性）、按星期 / 时间段的自定义计划
- i18n（中英文界面切换）
- 每日统计的可视化（7 天趋势小图）
