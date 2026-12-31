//! 提醒卡片：屏幕右下角无边框置顶小窗。
//!
//! - 护眼：右侧 20 秒倒计时环，每秒刷新，倒计时归零自动关窗；
//! - 喝水 / 久坐：右侧一个圆形字徽；
//! - 底部按钮：完成（关窗）/ 推迟 N 分钟（关窗并把该提醒的到期时间往后推）。

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, App, Bounds, ClickEvent, Context, FontWeight, Path, PathBuilder,
    Pixels, Point, Render, Window, canvas, div, ease_out_quint, point, prelude::*, px, rgb, rgba,
    svg,
};

use crate::platform;
use crate::reminder::Kind;
use crate::{AppState, log};

pub struct ReminderCard {
    kind: Kind,
    remaining: u32,
    total: u32,
    state: Rc<RefCell<AppState>>,
}

impl ReminderCard {
    pub fn new(
        cx: &mut Context<Self>,
        window: &Window,
        kind: Kind,
        state: Rc<RefCell<AppState>>,
    ) -> Self {
        let countdown = state.borrow().config.eye_countdown();

        // 弹窗创建后会被套上 WS_CAPTION 样式，Windows 11 会给这种窗口的顶边画一条
        // 1px 高亮线（露在圆角卡片上方，很突兀）；这里把标题栏样式去掉。
        platform::strip_popup_frame(platform::window_hwnd(window));

        if kind.is_countdown() {
            // 每秒 ticking 一次：扣减剩余秒数、重绘；到 0 自动关闭窗口。
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let finished = this
                        .update_in(cx, |this, window, cx| {
                            if this.remaining > 0 {
                                this.remaining -= 1;
                            }
                            cx.notify();
                            if this.remaining == 0 {
                                log(format!(
                                    "popup_closed kind={} reason=countdown_finished",
                                    this.kind.key()
                                ));
                                // 护眼倒计时归零自动关窗：和“完成”一样，从现在起重新计一个完整间隔
                                let mut s = this.state.borrow_mut();
                                s.close_popup(this.kind);
                                let secs = this.kind.interval_secs(&s.config);
                                s.next_due[this.kind.index()] =
                                    Instant::now() + Duration::from_secs(secs);
                                drop(s);
                                window.remove_window();
                                true
                            } else {
                                false
                            }
                        })
                        .unwrap_or(true);
                    if finished {
                        break;
                    }
                }
            })
            .detach();
        }

        Self {
            kind,
            remaining: countdown,
            total: countdown,
            state,
        }
    }

    fn close_with_reason(&mut self, window: &mut Window, reason: &str) {
        log(format!(
            "popup_closed kind={} reason={}",
            self.kind.key(),
            reason
        ));
        {
            let mut s = self.state.borrow_mut();
            // 关卡片：其它两档的倒计时按“卡片开着的时长”顺延（暂停期间不流逝）；
            // 本档从关闭这一刻起重新算一个完整间隔
            s.close_popup(self.kind);
            let secs = self.kind.interval_secs(&s.config);
            s.next_due[self.kind.index()] = Instant::now() + Duration::from_secs(secs);
        }
        window.remove_window();
    }

    fn handle_snooze(&mut self, window: &mut Window) {
        let secs = self.state.borrow().config.snooze_secs();
        log(format!(
            "popup_closed kind={} reason=snooze snooze_secs={secs}",
            self.kind.key()
        ));
        {
            let mut s = self.state.borrow_mut();
            // 其它两档按卡片开着的时长顺延；本档改到 snooze 分钟后
            s.close_popup(self.kind);
            s.next_due[self.kind.index()] = Instant::now() + Duration::from_secs(secs);
        }
        window.remove_window();
    }
}

impl Render for ReminderCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let (lang, snooze_min) = {
            let s = self.state.borrow();
            (s.config.lang(), s.config.snooze_min)
        };
        let t = lang.t();
        let accent = rgb(kind.accent());
        let accent_hover = rgb(kind.accent_hover());

        // 右侧视觉：护眼是倒计时环，其余是圆形字徽
        let visual = if kind.is_countdown() {
            let frac = (self.remaining as f32 / self.total.max(1) as f32).clamp(0.0, 1.0);
            let remaining = self.remaining;
            div()
                .relative()
                .size(px(64.0))
                .flex_none()
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds: Bounds<Pixels>, _, window: &mut Window, _cx: &mut App| {
                            let center = bounds.center();
                            let radius = px(26.0);
                            if let Some(path) =
                                arc_path(center, radius, 0.0, std::f32::consts::TAU, px(6.0))
                            {
                                window.paint_path(path, rgb(0xE2E8F0)); // 灰色轨道
                            }
                            if frac > 0.0
                                && let Some(path) = arc_path(
                                    center,
                                    radius,
                                    0.0,
                                    std::f32::consts::TAU * frac,
                                    px(6.0),
                                )
                            {
                                window.paint_path(path, accent); // 主色进度
                            }
                        },
                    )
                    .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0x0F172A))
                                .child(remaining.to_string()),
                        ),
                )
        } else {
            // 喝水 / 久坐：浅色圆底 + 同色系线性图标（SVG 由 assets::Assets 内嵌）
            div()
                .size(px(64.0))
                .flex_none()
                .rounded_full()
                .bg(rgb(kind.accent_soft()))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(kind.icon_path())
                        .size(px(32.0))
                        .text_color(rgb(kind.accent())),
                )
        };

        // 左侧文案 + 按钮
        let left = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(17.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0x0F172A))
                            .child(kind.title(lang)),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded_full()
                            .bg(rgb(kind.accent_soft()))
                            .text_size(px(11.0))
                            .text_color(rgb(kind.accent_text()))
                            .child(kind.badge(lang)),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(0x475569))
                    .line_height(px(19.0))
                    .child(kind.subtitle(lang)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .mt(px(8.0))
                    // 主按钮：完成 / 喝完了 / 活动完了
                    .child(
                        div()
                            .id("btn-done")
                            .px(px(14.0))
                            .py(px(7.0))
                            .rounded_lg()
                            .bg(accent)
                            .text_color(rgb(0xFFFFFF))
                            .text_size(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .hover(move |s| s.bg(accent_hover))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, _cx| {
                                this.close_with_reason(window, "done");
                            }))
                            .child(kind.done_label(lang)),
                    )
                    // 次按钮：推迟 N 分钟
                    .child(
                        div()
                            .id("btn-snooze")
                            .px(px(14.0))
                            .py(px(7.0))
                            .rounded_lg()
                            .bg(rgb(0xF1F5F9))
                            .text_color(rgb(0x334155))
                            .text_size(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(0xE2E8F0)))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, _cx| {
                                this.handle_snooze(window);
                            }))
                            .child(t.snooze_button(snooze_min)),
                    ),
            );

        let card = div()
            .size_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .px(px(20.0))
            .py(px(16.0))
            .rounded(px(18.0))
            .bg(rgb(0xFFFFFF))
            .border_1()
            .border_color(rgba(0x0F172A14))
            .child(left)
            .child(visual);

        // 进入动画：320ms 内从下方 20px 滑入并淡入
        // 窗口尺寸 = 卡片尺寸，避免出现“卡套卡”的第二层边
        card.with_animation(
            "card-enter",
            Animation::new(Duration::from_millis(320)).with_easing(ease_out_quint()),
            |card, delta| card.opacity(delta).relative().top(px((1.0 - delta) * 20.0)),
        )
    }
}

/// 用折线近似一段圆弧，返回可被 `window.paint_path` 填充的描边路径。
/// `start`/`sweep` 为弧度，0 在 12 点钟方向、顺时针为正。
fn arc_path(
    center: Point<Pixels>,
    radius: Pixels,
    start: f32,
    sweep: f32,
    width: Pixels,
) -> Option<Path> {
    if sweep <= 0.0 {
        return None;
    }
    let segments = ((sweep.abs() / std::f32::consts::TAU) * 96.0)
        .ceil()
        .max(2.0) as usize;
    let mut builder = PathBuilder::stroke(width);
    let point_at = |angle: f32| -> Point<Pixels> {
        point(
            center.x + radius * angle.sin(),
            center.y - radius * angle.cos(),
        )
    };
    builder.move_to(point_at(start));
    for i in 1..=segments {
        let a = start + sweep * (i as f32 / segments as f32);
        builder.line_to(point_at(a));
    }
    builder.build().ok()
}
