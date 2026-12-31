# 数值与配置校验（VALIDATION）

校验没有独立模块，规则分散在配置加载、CLI 参数解析与主页面输入三处；修改范围时必须保持它们一致。

## 规则总览

| 入口 | 位置 | 规则 | 非法 / 越界时 |
| --- | --- | --- | --- |
| 配置文件解析 | `app/src/config.rs::Config::load` | JSON 解析为 `Config`；`#[serde(default)]` 让缺少的字段取默认值 | 文件不存在 → 默认配置；解析失败 → 记 `config_parse_error` 并回退默认配置 |
| 配置范围夹取 | `Config::sanitized` | 数值字段 clamp 到下方范围表；`language` 由 serde 枚举校验（`auto` / `zh` / `en`） | 越界值静默夹到上下限 |
| CLI 调试覆盖 | `app/src/main.rs::parse_args` + `main` | `--eye-sec` / `--water-sec` / `--stand-sec` / `--countdown` / `--snooze` / `--idle-sec` 解析为数字后 `.max(1)` | 解析失败视为未提供；未知参数打印到 stderr；覆盖值存 `dev_*` 且 `#[serde(skip)]` 不写盘 |
| 主页面步进 | `app/src/main_window.rs::MainView::step` | 按 `NumField::range()` clamp，步长 1 | 夹到范围边界后保存 |
| 主页面直接输入 | `MainView::on_field_key` / `commit_edit` | 只接受 ASCII 数字、最多 3 位；回车或点击别处确认，Esc 取消；确认时 `clamp(range)` | 空 / 非数字不修改；越界夹到边界 |

## 范围表（两份定义必须同步）

| 配置字段 | 主页面字段 `NumField` | 最小值 | 最大值 | 默认值 |
| --- | --- | --- | --- | --- |
| `eye_interval_min` | `EyeInterval` | 1 | 120 | 20 |
| `eye_countdown_sec` | `EyeCountdown` | 1 | 60 | 20 |
| `water_interval_min` | `WaterInterval` | 1 | 240 | 60 |
| `stand_interval_min` | `StandInterval` | 1 | 240 | 60 |
| `snooze_min` | `Snooze` | 1 | 30 | 5 |
| `idle_reset_min` | `IdleReset` | 1 | 30 | 3 |

- 定义位置：`app/src/config.rs::Config::sanitized()` 与 `app/src/main_window.rs::NumField::range()`（后者注释注明与前者保持一致）
- 两份范围的一致性由单元测试 `main_window::tests::num_field_ranges_match_config_sanitized` 守护（`cargo test`）：只改一处、另一处没改时测试失败
- `README.md` / `README.zh-CN.md` 的 Configuration 表记录同一组范围，改范围时一并更新
- 布尔开关（`eye_enabled` / `water_enabled` / `stand_enabled`）只由 serde 按 bool 解析，无额外校验
- CLI 覆盖值不做上限校验（仅 `.max(1)`），只影响当前进程，不写回配置

## 示例

**正例：把护眼间隔上限从 120 调到 180 分钟** —— 同步修改 `Config::sanitized` 的 `clamp(1, 180)`、`NumField::EyeInterval` 的 `range()` 返回 `(1, 180)`，以及两份 README 的范围列；主页面输入 150 保存并重启后仍为 150。

**反例：只改 `Config::sanitized` 的上限** —— 主页面仍按旧的 `NumField::range()` 夹到 120，用户输入 150 会被界面改回 120，两个入口行为不一致。

**反例：删掉 `config.rs` 的 clamp，只依赖主页面输入校验** —— 手改 `config.json` 为 `"eye_interval_min": 0` 后重启会出现 0 分钟间隔。

## 检查清单

- [ ] 改任何数值范围：`Config::sanitized`、`NumField::range`、中英文 README 配置表同步（`cargo test` 会校验前两处一致）
- [ ] 新增配置字段：`Config` 结构体 + `Default` + `sanitized`（数值型）+ `NumField`（需要可编辑时）
- [ ] 新增 CLI 调试参数：`Args` / `parse_args` / `Config.dev_*`（`#[serde(skip)]`）/ 对应 `Config` 取值辅助方法
- [ ] 输入框改动：保持「只接受数字、最多 3 位、确认时 clamp、Esc 不保存」
- [ ] 相关日志：保存成功 `settings_saved`、保存失败 `config_save_error`、解析失败 `config_parse_error`
