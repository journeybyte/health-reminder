# 模块与复用约定（COMPONENT）

`app/src` 是单一二进制 crate 的扁平模块集合（没有子模块目录与独立组件库）；`tools/icon-gen` 是独立的图标生成二进制。修改某个模块前先看下表与依赖方向。

## 模块职责

| 模块 | 职责 | 对外关键项 |
| --- | --- | --- |
| `app/src/main.rs` | 入口与装配：日志、参数解析、单实例、配置 + 调试覆盖、`AppState`、托盘（Windows 线程 / macOS 主线程）、消息消费任务、1 秒调度器、主窗口与卡片窗口创建 | `AppState`、`log`、`open_reminder`、`open_main`、`set_tray_language` |
| `app/src/main_window.rs` | 主页面 `MainView`：倒计时看板、数字框步进 / 直接输入、开关、重置 / 立即提醒、通用设置、语言切换 | `MainView` |
| `app/src/card.rs` | 提醒卡片 `ReminderCard`：倒计时环、线性图标、滑入动画、完成 / 推迟 | `ReminderCard` |
| `app/src/reminder.rs` | 三档提醒的统一元数据：文案键、配色、图标路径、开关 / 间隔、`index` / `key` | `Kind`、`ALL_KINDS` |
| `app/src/config.rs` | `Config` 读写（JSON）、路径解析、范围夹取、`dev_*` 调试覆盖与 `lang()` | `Config` |
| `app/src/i18n.rs` | `Language`（配置）/ `Lang`（生效）/ `Texts` 文案表（`ZH` / `EN`） | `Language`、`Lang`、`Texts` |
| `app/src/platform.rs` | 平台差异唯一出口：单实例锁、空闲时长、开机自启、窗口置前、弹窗去边框、系统语言 | 同名跨平台函数（见 `docs/ARCHITECTURE.md`） |
| `app/src/assets.rs` | `AssetSource` 实现：把 `assets/icons/*.svg` 编译期 `include_bytes!` 内嵌给 `svg()` | `Assets` |
| `app/build.rs` | 构建脚本：Windows 目标下用 `winresource` 把 `app.ico` 编进 exe 资源 | — |
| `tools/icon-gen/src/main.rs` | 图标生成器：`icon.svg` → `app.ico`、`app.icns`、`tray-32.rgba`、`tray-22.rgba`、`app/docs/app-icon.png` | — |

## 依赖方向

```
main.rs ──┬─> main_window.rs ──┐
          ├─> card.rs ─────────┼─> AppState / log / open_reminder / set_tray_language（定义在 main.rs）
          ├─> config.rs ───────┼─> i18n.rs ──> platform::system_language
          ├─> reminder.rs ─────┘
          ├─> platform.rs ──────> config::config_dir / i18n::Lang
          ├─> assets.rs（作为 GPUI AssetSource 使用）
          └─> tray-icon（托盘图标与菜单）
tools/icon-gen 独立于 app crate：只读写 app/assets/brand 与 app/docs 下的文件
```

## 复用规则（单一来源）

| 关注点 | 定义位置 | 扩展 / 修改方式 |
| --- | --- | --- |
| 提醒档位属性（标题、配色、图标路径、间隔、开关） | `reminder.rs::Kind` | 改对应 `match` 分支；新档位还要扩 `Kind`、`ALL_KINDS` 与 `AppState.next_due` 的数组长度（当前固定 3 档） |
| 界面文案 | `i18n.rs::Texts` + `ZH` / `EN` | 结构体加字段，再在 `ZH`、`EN` 补值；漏一个字段编译不过 |
| 平台能力 | `platform.rs` | Windows / macOS 两套 `#[cfg]` 实现并用 `pub use` 导出同名函数；调用方保持平台无关 |
| 界面线性图标 | `app/assets/icons/*.svg` + `assets.rs::load` | 新增 SVG 后在 `load` 中加一条 `include_bytes!` 路径匹配；路径由 `Kind::icon_path()` 引用 |
| 品牌图标 / 托盘图标 | `app/assets/brand/icon.svg` | 改完在 `tools/icon-gen` 执行 `cargo run --release` 重新生成各产物，不手改生成物 |
| 数值范围 | `config.rs::Config::sanitized` 与 `main_window.rs::NumField::range` | 两处必须同步修改（见 `docs/VALIDATION.md`） |

## 示例

**正例：调整某档提醒的间隔或配色** —— 只改 `reminder.rs::Kind` 的对应分支，主页面、卡片、调度器都通过 `Kind` 的方法取到新值。

**正例：新增一条界面文案** —— 在 `i18n.rs::Texts` 加字段（按现有注释分组），再在 `ZH`、`EN` 两份常量补上值；结构体字段一一对应，漏翻会编译失败。

**反例：在 `main_window.rs` 里为某一档单独硬编码颜色，或用 `match kind` 自行拼文案** —— 主页面与卡片各写一份，`Kind` 不再是唯一来源；应扩 `Kind` 的方法或 `Texts` 字段。

**反例：改 `assets/brand/icon.svg` 后手动替换 `app.ico` / `tray-32.rgba`** —— 产物由 `tools/icon-gen` 统一生成，手改会与 `.icns`、预览图不一致。

## 检查清单

- [ ] 新增 / 修改提醒相关属性先看能否收敛到 `Kind`（文案另走 `Texts`）
- [ ] 改了 `Texts`：`ZH`、`EN` 两份都补齐，`cargo build` 通过
- [ ] 新增界面图标：`assets/icons/` 与 `assets.rs::load` 两处；改品牌图标后跑 `tools/icon-gen`
- [ ] 新增平台调用：只进 `platform.rs`，调用方不写平台 `cfg`
- [ ] 改数值范围：`Config::sanitized()` 与 `NumField::range()` 同步
- [ ] 新模块或依赖方向变化：同步更新本文件与 `docs/ARCHITECTURE.md`
