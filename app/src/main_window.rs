//! 主页面（MainView）：应用的主窗口，把「倒计时看板 + 设置」合在一页。
//!
//! - 三档提醒各自的实时倒计时（每秒重绘）、进度条、开关；
//! - 每一档都可以「重置计时」「立即提醒」，也可以自定义间隔（−/+ 步进，或点数字直接输入、回车确认）；
//! - 通用：推迟时长、离开重置、开机自启；
//! - 关掉主页面只是隐藏到托盘（应用继续在托盘运行），点托盘 / 菜单栏图标或托盘菜单「打开主页面」可再打开。

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    ClickEvent, Context, Div, FocusHandle, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent,
    Render, Stateful, Subscription, Window, div, prelude::*, px, relative, rgb, svg,
};

use crate::config::Config;
use crate::i18n::{Language, Texts};
use crate::platform;
use crate::reminder::Kind;
use crate::{AppState, fit_main_window_to_display, log, open_reminder, set_tray_language};

/// 主页面里 6 个可自定义的数字框
#[derive(Clone, Copy, PartialEq, Eq)]
enum NumField {
    EyeInterval,  // 护眼间隔（分钟）
    EyeCountdown, // 护眼倒计时（秒）
    WaterInterval,
    StandInterval,
    Snooze,
    IdleReset,
}

const NUM_FIELDS: usize = 6;

impl NumField {
    fn index(self) -> usize {
        match self {
            NumField::EyeInterval => 0,
            NumField::EyeCountdown => 1,
            NumField::WaterInterval => 2,
            NumField::StandInterval => 3,
            NumField::Snooze => 4,
            NumField::IdleReset => 5,
        }
    }

    fn key(self) -> &'static str {
        match self {
            NumField::EyeInterval => "eye_interval_min",
            NumField::EyeCountdown => "eye_countdown_sec",
            NumField::WaterInterval => "water_interval_min",
            NumField::StandInterval => "stand_interval_min",
            NumField::Snooze => "snooze_min",
            NumField::IdleReset => "idle_reset_min",
        }
    }

    /// 允许的范围（和 config.rs 的 sanitized 保持一致）
    fn range(self) -> (u32, u32) {
        match self {
            NumField::EyeInterval => (1, 120),
            NumField::EyeCountdown => (1, 60),
            NumField::WaterInterval => (1, 240),
            NumField::StandInterval => (1, 240),
            NumField::Snooze => (1, 30),
            NumField::IdleReset => (1, 30),
        }
    }

    /// 点 −/+ 时的步长：统一 1（想改大数可以直接点数字框输入）
    fn step(self) -> u32 {
        1
    }
}

#[derive(Clone, Copy)]
enum ToggleAction {
    Eye,
    Water,
    Stand,
    Autostart,
}

#[derive(Clone, Copy)]
enum BtnStyle {
    Primary,
    Soft,
}

pub struct MainView {
    state: Rc<RefCell<AppState>>,
    config: Config,
    focus_handles: Vec<FocusHandle>,
    editing: Option<NumField>,
    edit_buffer: String,
    /// 窗口关闭（实体释放）时把 state.main_open 复位
    _release_sub: Subscription,
}

impl MainView {
    pub fn new(window: &Window, cx: &mut Context<Self>, state: Rc<RefCell<AppState>>) -> Self {
        let config = state.borrow().config.clone();
        let st = state.clone();
        let _release_sub = cx.on_release(move |_this, _cx| {
            let mut s = st.borrow_mut();
            s.main_open = false;
            s.main_hwnd = 0;
            s.main_window = None;
            log("main_closed");
        });
        let focus_handles: Vec<FocusHandle> = (0..NUM_FIELDS).map(|_| cx.focus_handle()).collect();

        // 每秒刷新一次让倒计时 / 进度条动起来，顺便检查窗口是否还放得下（运行中改分辨率 / 缩放后自动收高度）；
        // 窗口关闭后实体被释放，update_in 返回 Err 就退出循环
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this
                    .update_in(cx, |_this, window, cx| {
                        fit_main_window_to_display(window, cx);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        Self {
            state,
            config,
            focus_handles,
            editing: None,
            edit_buffer: String::new(),
            _release_sub,
        }
    }

    // ---- 配置读写 ----

    fn value_of(&self, field: NumField) -> u32 {
        let c = &self.config;
        match field {
            NumField::EyeInterval => c.eye_interval_min,
            NumField::EyeCountdown => c.eye_countdown_sec,
            NumField::WaterInterval => c.water_interval_min,
            NumField::StandInterval => c.stand_interval_min,
            NumField::Snooze => c.snooze_min,
            NumField::IdleReset => c.idle_reset_min,
        }
    }

    fn set_value(&mut self, field: NumField, v: u32) {
        let c = &mut self.config;
        match field {
            NumField::EyeInterval => c.eye_interval_min = v,
            NumField::EyeCountdown => c.eye_countdown_sec = v,
            NumField::WaterInterval => c.water_interval_min = v,
            NumField::StandInterval => c.stand_interval_min = v,
            NumField::Snooze => c.snooze_min = v,
            NumField::IdleReset => c.idle_reset_min = v,
        }
    }

    /// 保存到磁盘 + 通知调度器按新配置重排计时 + 重绘
    fn commit(&mut self, cx: &mut Context<Self>, what: &str) {
        self.state.borrow_mut().apply_config(self.config.clone());
        match self.config.save() {
            Ok(()) => log(format!("settings_saved change={what}")),
            Err(e) => log(format!("config_save_error {e}")),
        }
        cx.notify();
    }

    /// 切换界面语言：立即生效（主页面重绘 + 窗口标题 + 托盘菜单/提示文案更新）并写入配置。
    /// 注意：不能走 `commit()`（它会重排全部计时），切语言不该把倒计时重置掉。
    fn set_language(&mut self, choice: Language, window: &mut Window, cx: &mut Context<Self>) {
        // 用户明确选了语言 → 清掉命令行 `--lang` 调试覆盖，让选择真正生效
        self.config.dev_lang = None;
        self.config.language = choice;
        let resolved = self.state.borrow_mut().set_language(choice);
        if let Err(e) = self.config.save() {
            log(format!("config_save_error {e}"));
        }
        set_tray_language(&self.state.borrow(), resolved);
        window.set_window_title(resolved.t().app_title);
        log(format!(
            "language_set language={} effective={}",
            choice.key(),
            resolved.key()
        ));
        cx.notify();
    }

    // ---- 步进 / 数字输入 ----

    fn step(&mut self, field: NumField, dir: i32, cx: &mut Context<Self>) {
        let (min, max) = field.range();
        let v = (self.value_of(field) as i32 + dir * field.step() as i32)
            .clamp(min as i32, max as i32) as u32;
        self.set_value(field, v);
        self.commit(cx, &format!("{}={}", field.key(), v));
    }

    fn begin_edit(&mut self, field: NumField, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = Some(field);
        // 点进输入框就清空缓冲区（原值会以灰色占位显示）：
        // 直接打字就是“替换原值”，不会拼在原值后面变成 203 这种数字
        self.edit_buffer.clear();
        window.focus(&self.focus_handles[field.index()], cx);
        cx.notify();
    }

    fn on_field_key(&mut self, field: NumField, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.editing != Some(field) {
            return;
        }
        let key = ev.keystroke.key.as_str();
        if key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("return") {
            self.commit_edit(cx);
            return;
        }
        if key.eq_ignore_ascii_case("escape") {
            self.editing = None;
            cx.notify();
            return;
        }
        if key.eq_ignore_ascii_case("backspace") || key.eq_ignore_ascii_case("delete") {
            self.edit_buffer.pop();
            cx.notify();
            return;
        }
        // 只接受数字（最多 3 位）
        let typed = match ev.keystroke.key_char.as_deref() {
            Some(ch) => Some(ch.to_string()),
            None if key.len() == 1 => Some(key.to_string()),
            None => None,
        };
        if let Some(ch) = typed
            && ch.len() == 1
            && ch.as_bytes()[0].is_ascii_digit()
            && self.edit_buffer.len() < 3
        {
            self.edit_buffer.push_str(&ch);
            cx.notify();
        }
    }

    fn commit_edit(&mut self, cx: &mut Context<Self>) {
        let Some(field) = self.editing.take() else {
            return;
        };
        if let Ok(v) = self.edit_buffer.trim().parse::<u32>() {
            let (min, max) = field.range();
            let v = v.clamp(min, max);
            self.set_value(field, v);
            let what = format!("{}={}", field.key(), v);
            self.commit(cx, &what);
        } else {
            cx.notify();
        }
    }

    // ---- 开关 / 计时操作 ----

    fn toggle(&mut self, action: ToggleAction, cx: &mut Context<Self>) {
        let what = match action {
            ToggleAction::Eye => {
                self.config.eye_enabled = !self.config.eye_enabled;
                format!("eye_enabled={}", self.config.eye_enabled)
            }
            ToggleAction::Water => {
                self.config.water_enabled = !self.config.water_enabled;
                format!("water_enabled={}", self.config.water_enabled)
            }
            ToggleAction::Stand => {
                self.config.stand_enabled = !self.config.stand_enabled;
                format!("stand_enabled={}", self.config.stand_enabled)
            }
            ToggleAction::Autostart => {
                let target = !platform::autostart_enabled();
                let ok = platform::set_autostart(target);
                log(format!("autostart_set enabled={target} ok={ok}"));
                format!("autostart={target}")
            }
        };
        self.commit(cx, &what);
    }

    /// 重置某一档的计时：从“现在”开始重新计一个完整间隔
    fn reset_timer(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let secs = kind.interval_secs(&self.config);
        self.state
            .borrow_mut()
            .reschedule(kind, Duration::from_secs(secs));
        log(format!("timers_reset kind={} next_in={secs}s", kind.key()));
        cx.notify();
    }

    /// 重置全部计时
    fn reset_all(&mut self, cx: &mut Context<Self>) {
        self.state.borrow_mut().reschedule_all();
        log("timers_reset kind=all");
        cx.notify();
    }

    /// 立即弹一次提醒（和托盘菜单里的“测试”项走同一条路径）
    fn trigger_now(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let opened = {
            let mut s = self.state.borrow_mut();
            if s.popup_open() {
                false
            } else {
                s.open_popup(kind);
                true
            }
        };
        if opened {
            log(format!("manual_trigger kind={}", kind.key()));
            let st = self.state.clone();
            open_reminder(cx, kind, st);
        } else {
            log("popup_skipped reason=already_open");
        }
        cx.notify();
    }

    // ---- 小控件 ----

    fn btn(
        &self,
        id: String,
        label: &'static str,
        style: BtnStyle,
        cx: &mut Context<Self>,
        handler: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let base = div()
            .id(id)
            .px(px(10.0))
            .py(px(5.0))
            .rounded(px(7.0))
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| handler(this, window, cx)),
            )
            .child(label);
        match style {
            BtnStyle::Primary => base
                .bg(rgb(0x2563EB))
                .text_color(rgb(0xFFFFFF))
                .hover(|s| s.bg(rgb(0x1D4ED8))),
            BtnStyle::Soft => base
                .bg(rgb(0xE2E8F0))
                .text_color(rgb(0x334155))
                .hover(|s| s.bg(rgb(0xCBD5E1))),
        }
    }

    fn toggle_el(
        &self,
        id: &'static str,
        checked: bool,
        action: ToggleAction,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let base = div()
            .id(id)
            .w(px(40.0))
            .h(px(22.0))
            .rounded_full()
            .bg(if checked {
                rgb(0x2563EB)
            } else {
                rgb(0xCBD5E1)
            })
            .flex()
            .items_center()
            .cursor_pointer();
        let base = if checked {
            base.justify_end()
        } else {
            base.justify_start()
        };
        base.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| this.toggle(action, cx)))
            .child(
                div()
                    .size(px(16.0))
                    .rounded_full()
                    .bg(rgb(0xFFFFFF))
                    .mx(px(3.0)),
            )
    }

    /// 语言分段开关里的一项（`自动 / 中文 / English`）
    fn lang_option(
        &self,
        choice: Language,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let selected = self.config.language == choice;
        let base = div()
            .id(format!("lang-{}", choice.key()))
            .px(px(10.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.set_language(choice, window, cx)
            }))
            .child(label);
        if selected {
            base.bg(rgb(0x2563EB)).text_color(rgb(0xFFFFFF))
        } else {
            base.bg(rgb(0xE2E8F0))
                .text_color(rgb(0x334155))
                .hover(|s| s.bg(rgb(0xCBD5E1)))
        }
    }

    /// `[自动] [中文] [English]` 三段选择
    fn lang_switch(&self, t: &'static Texts, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(self.lang_option(Language::Auto, t.lang_auto, cx))
            .child(self.lang_option(Language::Zh, t.lang_zh, cx))
            .child(self.lang_option(Language::En, t.lang_en, cx))
    }

    fn step_btn(
        &self,
        id: String,
        symbol: &'static str,
        field: NumField,
        dir: i32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .size(px(22.0))
            .rounded(px(6.0))
            .bg(rgb(0xE2E8F0))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(14.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(0x334155))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0xCBD5E1)))
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _window, cx| this.step(field, dir, cx)),
            )
            .child(symbol)
    }

    /// 可点击编辑的数字框：
    /// - 单击进入编辑：原值变成蓝底白字的“选中”样式（直接打字即替换它）；
    /// - 回车，或点窗口里其他任何地方 → 确认并退出编辑；
    /// - Esc → 取消并恢复原值；输空就回车/点别处 → 也按取消处理。
    fn num_field_el(
        &self,
        field: NumField,
        _window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let idx = field.index();
        let editing = self.editing == Some(field);
        let value = self.value_of(field).to_string();

        // 框里显示什么：编辑中显示正在输入的内容；缓冲为空时把原值画成“选中”样式
        let text_box = div()
            .px(px(2.0))
            .rounded(px(3.0))
            .text_size(px(13.0))
            .font_weight(FontWeight::MEDIUM);
        let text_box = if editing && self.edit_buffer.is_empty() {
            text_box
                .bg(rgb(0x2563EB))
                .text_color(rgb(0xFFFFFF))
                .child(value)
        } else if editing {
            text_box
                .text_color(rgb(0x0F172A))
                .child(self.edit_buffer.clone())
        } else {
            text_box.text_color(rgb(0x0F172A)).child(value)
        };

        div()
            .id(format!("num-{idx}"))
            .track_focus(&self.focus_handles[idx])
            .w(px(46.0))
            .flex()
            .justify_center()
            .px(px(4.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(if editing {
                rgb(0x2563EB)
            } else {
                rgb(0xE2E8F0)
            })
            .bg(rgb(0xFFFFFF))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.begin_edit(field, window, cx)
            }))
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, _window, cx| {
                this.on_field_key(field, ev, cx)
            }))
            .child(text_box)
    }

    /// `[−] [数字框] 单位 [+]`
    fn stepper_el(
        &self,
        id_prefix: &str,
        field: NumField,
        unit: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(self.step_btn(format!("{id_prefix}-dec"), "−", field, -1, cx))
            .child(self.num_field_el(field, window, cx))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(0x64748B))
                    .child(unit),
            )
            .child(self.step_btn(format!("{id_prefix}-inc"), "+", field, 1, cx))
    }

    /// 某一档提醒的区块：标题 + 开关 + 倒计时 + 进度条 + 间隔自定义 + 重置/立即提醒
    fn kind_section(&self, kind: Kind, window: &Window, cx: &mut Context<Self>) -> Div {
        let lang = self.config.lang();
        let t = lang.t();
        let idx = kind.index();
        let enabled = kind.enabled(&self.config);
        let (next_due, idle_paused, popup, popup_since) = {
            let s = self.state.borrow();
            (s.next_due[idx], s.idle_paused, s.popup, s.popup_since)
        };
        let interval = kind.interval_secs(&self.config).max(1);
        // 卡片开着时整体暂停：剩余时间按卡片打开那一刻算（不随现在流逝）
        let base = popup_since.unwrap_or_else(Instant::now);
        let rem = next_due.saturating_duration_since(base).as_secs();

        let (countdown_text, countdown_color, frac) = if !enabled {
            (t.state_off.to_string(), rgb(0x94A3B8), 0.0_f32)
        } else if idle_paused {
            (t.state_paused.to_string(), rgb(0xD97706), 0.0)
        } else if popup == Some(kind) {
            // 这一档的提醒卡片正开着：等用户处理，不计时
            (t.state_reminding.to_string(), rgb(kind.accent()), 0.0)
        } else if popup.is_some() {
            // 别的提醒卡片开着：所有倒计时一并暂停
            (t.state_paused.to_string(), rgb(0xD97706), 0.0)
        } else {
            (
                fmt_secs(rem),
                rgb(0x0F172A),
                (rem as f32 / interval as f32).clamp(0.0, 1.0),
            )
        };

        let toggle_action = match kind {
            Kind::Eye => ToggleAction::Eye,
            Kind::Water => ToggleAction::Water,
            Kind::Stand => ToggleAction::Stand,
        };
        let (field, unit) = match kind {
            Kind::Eye => (NumField::EyeInterval, t.unit_min),
            Kind::Water => (NumField::WaterInterval, t.unit_min),
            Kind::Stand => (NumField::StandInterval, t.unit_min),
        };

        let header = div()
            .flex()
            .flex_row()
            .justify_between()
            .items_center()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        // 浅色圆底 + 同色系线性图标
                        div()
                            .size(px(28.0))
                            .rounded_full()
                            .bg(rgb(kind.accent_soft()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(kind.icon_path())
                                    .size(px(17.0))
                                    .text_color(rgb(kind.accent())),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0x0F172A))
                            .child(kind.panel_title(lang)),
                    ),
            )
            .child(self.toggle_el(
                match kind {
                    Kind::Eye => "t-eye",
                    Kind::Water => "t-water",
                    Kind::Stand => "t-stand",
                },
                enabled,
                toggle_action,
                cx,
            ));

        let countdown_row = div()
            .flex()
            .flex_row()
            .justify_between()
            .items_end()
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(0x64748B))
                    .child(t.next_reminder),
            )
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(countdown_color)
                    .child(countdown_text),
            );

        let bar = div()
            .w_full()
            .h(px(4.0))
            .rounded_full()
            .bg(rgb(0xE2E8F0))
            .child(
                div()
                    .h_full()
                    .rounded_full()
                    .bg(rgb(kind.accent()))
                    .w(relative(frac)),
            );

        let actions = div()
            .flex()
            .flex_row()
            .justify_between()
            .items_center()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(0x64748B))
                            .child(t.interval),
                    )
                    .child(self.stepper_el(
                        match kind {
                            Kind::Eye => "eye-int",
                            Kind::Water => "water-int",
                            Kind::Stand => "stand-int",
                        },
                        field,
                        unit,
                        window,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(self.btn(
                        format!("reset-{}", kind.key()),
                        t.reset_timer,
                        BtnStyle::Soft,
                        cx,
                        move |this, _w, cx| this.reset_timer(kind, cx),
                    ))
                    .child(self.btn(
                        format!("now-{}", kind.key()),
                        t.remind_now,
                        BtnStyle::Primary,
                        cx,
                        move |this, _w, cx| this.trigger_now(kind, cx),
                    )),
            );

        div()
            .flex()
            .flex_col()
            .bg(rgb(0xFFFFFF))
            .border_1()
            .border_color(rgb(0xE2E8F0))
            .rounded(px(12.0))
            .p(px(14.0))
            .gap(px(8.0))
            .child(header)
            .child(countdown_row)
            .child(bar)
            .child(actions)
    }
}

fn fmt_secs(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn labeled_row(label: &'static str, right: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .child(
            div()
                .text_size(px(13.0))
                .text_color(rgb(0x334155))
                .child(label),
        )
        .child(right)
}

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let idle_paused = self.state.borrow().idle_paused;
        // 界面语言：每次重绘时读取（切换语言后 cx.notify() 会立刻用新文案重绘）
        let lang = self.config.lang();
        let t = lang.t();

        let header = div()
            .flex()
            .flex_row()
            .justify_between()
            .items_start()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0x0F172A))
                            .child(t.app_title),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(if idle_paused {
                                rgb(0xD97706)
                            } else {
                                rgb(0x64748B)
                            })
                            .child(if idle_paused {
                                t.subtitle_idle
                            } else {
                                t.subtitle
                            }),
                    ),
            )
            .child(self.btn(
                "reset-all".into(),
                t.reset_all,
                BtnStyle::Soft,
                cx,
                |this, _w, cx| this.reset_all(cx),
            ));

        let eye = self.kind_section(Kind::Eye, window, cx);
        let water = self.kind_section(Kind::Water, window, cx);
        let stand = self.kind_section(Kind::Stand, window, cx);

        let common = div()
            .flex()
            .flex_col()
            .bg(rgb(0xFFFFFF))
            .border_1()
            .border_color(rgb(0xE2E8F0))
            .rounded(px(12.0))
            .p(px(14.0))
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0x0F172A))
                    .child(t.section_general),
            )
            .child(labeled_row(
                t.eye_countdown_label,
                self.stepper_el("eye-cd", NumField::EyeCountdown, t.unit_sec, window, cx),
            ))
            .child(labeled_row(
                t.snooze_delay_label,
                self.stepper_el("snooze", NumField::Snooze, t.unit_min, window, cx),
            ))
            .child(labeled_row(
                t.idle_reset_label,
                self.stepper_el("idle", NumField::IdleReset, t.unit_min, window, cx),
            ))
            .child(labeled_row(
                t.autostart_label,
                self.toggle_el(
                    "t-auto",
                    platform::autostart_enabled(),
                    ToggleAction::Autostart,
                    cx,
                ),
            ))
            .child(labeled_row(t.language_label, self.lang_switch(t, cx)));

        let footer = div()
            .flex()
            .flex_row()
            .justify_between()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(0x64748B))
                            .child(t.tip),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.0))
                            .text_color(rgb(0x94A3B8))
                            .child(cfg_path_text()),
                    ),
            )
            .child(self.btn(
                "hide-to-tray".into(),
                t.hide_to_tray,
                BtnStyle::Soft,
                cx,
                |_this, window, _cx| window.remove_window(),
            ));

        // 窗口被屏幕工作区压矮时，内容区占满剩余高度并纵向滚动；屏幕够高时布局与原来一致
        let content = div()
            .id("main-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(20.0))
            .gap(px(10.0))
            .child(header)
            .child(eye)
            .child(water)
            .child(stand)
            .child(common)
            .child(footer);

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0xF8FAFC))
            // 点窗口里任何地方（包括空白处 / 按钮）：正在编辑的数字框先按“确认”退出编辑
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                    if this.editing.is_some() {
                        this.commit_edit(cx);
                    }
                }),
            )
            .child(content)
    }
}

fn cfg_path_text() -> String {
    Config::config_path().display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `NumField::range()` 必须与 `Config::sanitized()` 的夹取范围逐项一致（docs/VALIDATION.md）。
    /// 任一处改了范围另一处没改，这个测试就会失败。
    #[test]
    fn num_field_ranges_match_config_sanitized() {
        let low = Config {
            eye_interval_min: 0,
            eye_countdown_sec: 0,
            water_interval_min: 0,
            stand_interval_min: 0,
            snooze_min: 0,
            idle_reset_min: 0,
            ..Config::default()
        }
        .sanitized();
        let high = Config {
            eye_interval_min: u32::MAX,
            eye_countdown_sec: u32::MAX,
            water_interval_min: u32::MAX,
            stand_interval_min: u32::MAX,
            snooze_min: u32::MAX,
            idle_reset_min: u32::MAX,
            ..Config::default()
        }
        .sanitized();

        let config_low = [
            low.eye_interval_min,
            low.eye_countdown_sec,
            low.water_interval_min,
            low.stand_interval_min,
            low.snooze_min,
            low.idle_reset_min,
        ];
        let config_high = [
            high.eye_interval_min,
            high.eye_countdown_sec,
            high.water_interval_min,
            high.stand_interval_min,
            high.snooze_min,
            high.idle_reset_min,
        ];
        let fields = [
            NumField::EyeInterval,
            NumField::EyeCountdown,
            NumField::WaterInterval,
            NumField::StandInterval,
            NumField::Snooze,
            NumField::IdleReset,
        ];

        assert_eq!(fields.len(), NUM_FIELDS);
        for (i, field) in fields.into_iter().enumerate() {
            assert_eq!(field.index(), i);
            assert_eq!(
                field.range(),
                (config_low[i], config_high[i]),
                "{} 的范围与 Config::sanitized 不一致",
                field.key()
            );
        }
    }
}
