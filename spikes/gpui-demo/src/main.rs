//! gpui-demo —— 健康提醒助手 · GPUI 路线技术验证（spike）
//!
//! 验证三件事：
//! 1. 托盘常驻：`tray-icon` 在独立线程创建并维持 Win32 消息循环，菜单「立即护眼（测试）」「退出」。
//! 2. 定时提醒：默认每 20 分钟触发一次（`--interval` 可调，方便测试）。
//! 3. 护眼卡片：屏幕右下角无边框置顶小窗，滑入 + 20 秒倒计时环 +「完成 / 推迟 5 分钟」，
//!    倒计时结束自动关闭窗口。
//!
//! 所有关键节点写入日志（默认 `%TEMP%\gpui-demo.log`），供 `..\bench\measure.ps1` 统计。

use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt, App, AsyncApp, Bounds, ClickEvent, Context, FontWeight, Path,
    PathBuilder, Pixels, Point, Render, Window, WindowBackgroundAppearance, WindowBounds,
    WindowKind, WindowOptions, canvas, div, ease_out_quint, point, prelude::*, px, rgb, rgba,
    size,
};
use gpui_platform::application;
use tray_icon::{
    Icon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

// ---------------------------------------------------------------------------
// 常量
// ---------------------------------------------------------------------------

/// 护眼卡片窗口尺寸（逻辑像素）
const CARD_W: f32 = 396.0;
const CARD_H: f32 = 150.0;
/// 卡片距屏幕右边缘 / 下边缘（扣除任务栏占位）的留白
const SCREEN_MARGIN: f32 = 24.0;
const TASKBAR_ALLOWANCE: f32 = 56.0;

// ---------------------------------------------------------------------------
// 日志：同时写 stdout 和日志文件，每行带“距进程启动的秒数”
// ---------------------------------------------------------------------------

static START: OnceLock<Instant> = OnceLock::new();
static LOG_FILE: OnceLock<Mutex<Option<File>>> = OnceLock::new();

fn log(msg: impl AsRef<str>) {
    let elapsed = START.get_or_init(Instant::now).elapsed();
    let line = format!("[+{:>8.3}s] {}", elapsed.as_secs_f64(), msg.as_ref());
    println!("{line}");
    let _ = std::io::stdout().flush();
    if let Some(lock) = LOG_FILE.get() {
        if let Ok(mut guard) = lock.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = writeln!(file, "{line}");
                let _ = file.flush();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 配置与命令行参数
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Config {
    /// 多久提醒一次（默认 20 分钟，对应 20-20-20 法则的 20 分钟）
    interval: Duration,
    /// 护眼倒计时时长（默认 20 秒）
    countdown_secs: u32,
    /// “推迟”后再提醒的等待时长（默认 5 分钟）
    snooze_secs: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(20 * 60),
            countdown_secs: 20,
            snooze_secs: 5 * 60,
        }
    }
}

fn parse_args() -> (Config, Option<PathBuf>) {
    let mut config = Config::default();
    let mut log_path = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--interval" => {
                if let Some(v) = args.next().and_then(|s| s.parse::<u64>().ok()) {
                    config.interval = Duration::from_secs(v.max(1));
                }
            }
            "--countdown" => {
                if let Some(v) = args.next().and_then(|s| s.parse::<u32>().ok()) {
                    config.countdown_secs = v.max(1);
                }
            }
            "--snooze" => {
                if let Some(v) = args.next().and_then(|s| s.parse::<u64>().ok()) {
                    config.snooze_secs = v.max(1);
                }
            }
            "--log" => {
                if let Some(v) = args.next() {
                    log_path = Some(PathBuf::from(v));
                }
            }
            "--help" | "-h" => {
                println!(
                    "用法: gpui-demo [--interval 秒] [--countdown 秒] [--snooze 秒] [--log 日志文件]"
                );
                std::process::exit(0);
            }
            other => eprintln!("未知参数: {other}"),
        }
    }
    (config, log_path)
}

// ---------------------------------------------------------------------------
// 托盘线程与 UI 线程之间的消息
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum Msg {
    /// 立即弹出护眼卡片
    Trigger,
    /// 推迟 N 秒后再弹
    Snooze(u64),
    /// 退出
    Quit,
}

// ---------------------------------------------------------------------------
// 托盘图标：代码生成 32x32 RGBA，免去资源文件
// ---------------------------------------------------------------------------

fn make_tray_icon() -> Icon {
    const S: i32 = 32;
    let c = (S as f32 - 1.0) / 2.0;
    let mut rgba = vec![0u8; (S * S * 4) as usize];
    for y in 0..S {
        for x in 0..S {
            let (fx, fy) = (x as f32, y as f32);
            // 圆角方形（圆角半径 6）：到边角的距离
            let qx = (fx - c).abs() - (c - 6.0);
            let qy = (fy - c).abs() - (c - 6.0);
            let outside =
                (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - 6.0;
            if outside > 0.0 {
                continue; // 圆角外保持透明
            }
            let dist = ((fx - c).powi(2) + (fy - c).powi(2)).sqrt();
            // 蓝底 + 白色眼白 + 蓝色瞳孔
            let (r, g, b) = if dist < 4.5 {
                (0x3B, 0x82, 0xF6)
            } else if dist < 9.0 {
                (0xFF, 0xFF, 0xFF)
            } else {
                (0x25, 0x63, 0xEB)
            };
            let i = ((y * S + x) * 4) as usize;
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = 0xFF;
        }
    }
    Icon::from_rgba(rgba, S as u32, S as u32).expect("tray icon rgba 不合法")
}

/// 在独立线程创建托盘图标，并维持 Win32 消息循环（tray-icon 在 Windows 上的要求）。
fn spawn_tray(tx: async_channel::Sender<Msg>) {
    std::thread::Builder::new()
        .name("tray".into())
        .spawn(move || {
            let menu = Menu::new();
            let item_test = MenuItem::with_id("eye_rest_now", "立即护眼（测试）", true, None);
            let item_quit = MenuItem::with_id("quit", "退出", true, None);
            let sep = PredefinedMenuItem::separator();
            menu.append_items(&[&item_test, &sep, &item_quit])
                .expect("组装托盘菜单失败");

            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip("GPUI 健康提醒 Demo")
                .with_icon(make_tray_icon())
                .build()
                .expect("创建托盘图标失败");

            let handler: tray_icon::menu::MenuEventHandler =
                std::sync::Arc::new(move |event: MenuEvent| match event.id().0.as_str() {
                    "eye_rest_now" => {
                        let _ = tx.send_blocking(Msg::Trigger);
                    }
                    "quit" => {
                        let _ = tx.send_blocking(Msg::Quit);
                    }
                    _ => {}
                });
            MenuEvent::set_event_handler(Some(handler));

            log("tray_ready");

            // 托盘图标的隐藏窗口依赖线程消息泵，这里手动 pump
            unsafe {
                use windows::Win32::UI::WindowsAndMessaging::{
                    DispatchMessageW, GetMessageW, MSG, TranslateMessage,
                };
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            drop(tray);
            log("tray_thread_exit");
        })
        .expect("启动托盘线程失败");
}

// ---------------------------------------------------------------------------
// 护眼卡片视图
// ---------------------------------------------------------------------------

struct EyeRestCard {
    remaining: u32,
    total: u32,
    snooze_secs: u64,
    tx: async_channel::Sender<Msg>,
}

impl EyeRestCard {
    fn new(
        cx: &mut Context<Self>,
        window: &Window,
        config: Config,
        tx: async_channel::Sender<Msg>,
    ) -> Self {
        // 每秒 ticking 一次：扣减剩余秒数、重绘；到 0 自动关闭窗口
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
                            log("popup_closed reason=countdown_finished");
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

        Self {
            remaining: config.countdown_secs,
            total: config.countdown_secs,
            snooze_secs: config.snooze_secs,
            tx,
        }
    }
}

impl Render for EyeRestCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frac = (self.remaining as f32 / self.total.max(1) as f32).clamp(0.0, 1.0);
        let remaining = self.remaining;

        // 右侧倒计时环：canvas 画背景轨道 + 进度弧，中间叠加剩余秒数
        let ring = div()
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
                        if frac > 0.0 {
                            if let Some(path) = arc_path(
                                center,
                                radius,
                                0.0,
                                std::f32::consts::TAU * frac,
                                px(6.0),
                            ) {
                                window.paint_path(path, rgb(0x2563EB)); // 蓝色进度
                            }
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
            );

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
                            .child("护眼时间到"),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded_full()
                            .bg(rgb(0xDBEAFE))
                            .text_size(px(11.0))
                            .text_color(rgb(0x1D4ED8))
                            .child("20-20-20"),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(0x475569))
                    .line_height(px(19.0))
                    .child("看向 6 米外的远处，让眼睛放松 20 秒"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .mt(px(8.0))
                    // 主按钮：完成（关闭卡片）
                    .child(
                        div()
                            .id("btn-done")
                            .px(px(14.0))
                            .py(px(7.0))
                            .rounded_lg()
                            .bg(rgb(0x2563EB))
                            .text_color(rgb(0xFFFFFF))
                            .text_size(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(0x1D4ED8)))
                            .on_click(cx.listener(|_this, _: &ClickEvent, window, _cx| {
                                log("popup_closed reason=done");
                                window.remove_window();
                            }))
                            .child("完成"),
                    )
                    // 次按钮：推迟 5 分钟（关闭卡片并通过 channel 让主循环 5 分钟后再弹）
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
                                log(format!("popup_closed reason=snooze snooze_secs={}", this.snooze_secs));
                                let _ = this.tx.send_blocking(Msg::Snooze(this.snooze_secs));
                                window.remove_window();
                            }))
                            .child("推迟 5 分钟"),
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
            .child(ring);

        // 进入动画：320ms 内从下方 20px 滑入并淡入
        // 窗口尺寸 = 卡片尺寸（不再留外圈给阴影），避免出现“卡套卡”的第二层边
        card.with_animation(
            "card-enter",
            Animation::new(Duration::from_millis(320)).with_easing(ease_out_quint()),
            |card, delta| card.opacity(delta).relative().top(px((1.0 - delta) * 20.0)),
        )
    }
}

/// 用折线近似一段圆弧，返回可被 `window.paint_path` 填充的描边路径。
/// `start`/`sweep` 为弧度，0 在 12 点钟方向、顺时针为正。
fn arc_path(center: Point<Pixels>, radius: Pixels, start: f32, sweep: f32, width: Pixels) -> Option<Path> {
    if sweep <= 0.0 {
        return None;
    }
    let segments = ((sweep.abs() / std::f32::consts::TAU) * 96.0).ceil().max(2.0) as usize;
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

// ---------------------------------------------------------------------------
// 打开护眼卡片窗口（右下角、无边框、置顶、不抢焦点、透明背景）
// ---------------------------------------------------------------------------

fn open_eye_rest(cx: &mut App, config: Config, tx: async_channel::Sender<Msg>) {
    if !cx.windows().is_empty() {
        log("popup_skipped reason=already_open");
        return;
    }
    let Some(display) = cx.primary_display().or_else(|| cx.displays().into_iter().next()) else {
        log("popup_skipped reason=no_display");
        return;
    };

    let win_size = size(px(CARD_W), px(CARD_H));
    let margin = px(SCREEN_MARGIN);
    let screen = display.bounds();
    let origin = screen.bottom_right()
        - point(
            win_size.width + margin,
            win_size.height + margin + px(TASKBAR_ALLOWANCE),
        );
    let bounds = Bounds {
        origin,
        size: win_size,
    };

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id: Some(display.id()),
        titlebar: None,
        window_background: WindowBackgroundAppearance::Transparent,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };

    cx.open_window(options, move |window, cx| {
        cx.new(|cx| EyeRestCard::new(cx, window, config, tx))
    })
    .detach_and_log_err(cx);

    log(format!(
        "popup_opened countdown_secs={} origin=({},{})",
        config.countdown_secs, origin.x, origin.y
    ));
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

fn main() {
    let _ = START.set(Instant::now());
    let (config, log_path) = parse_args();

    let path = log_path.unwrap_or_else(|| std::env::temp_dir().join("gpui-demo.log"));
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&path)
        .ok();
    let _ = LOG_FILE.set(Mutex::new(file));

    log(format!(
        "process_start interval={}s countdown={}s snooze={}s log={}",
        config.interval.as_secs(),
        config.countdown_secs,
        config.snooze_secs,
        path.display()
    ));

    // 托盘线程 -> UI 线程的消息通道
    let (tx, rx) = async_channel::unbounded::<Msg>();
    spawn_tray(tx.clone());

    // 托盘应用：最后一个窗口关闭后不能自动退出（默认 QuitMode 会在最后一个窗口关闭时结束进程）
    application()
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut App| {
        log("gpui_app_launching");

        // 任务 1：消费托盘消息（立即测试 / 推迟 / 退出）
        let rx = rx.clone();
        let tx_msgs = tx.clone();
        cx.spawn(async move |cx: &mut AsyncApp| {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    Msg::Trigger => {
                        let tx = tx_msgs.clone();
                        cx.update(|cx| open_eye_rest(cx, config, tx));
                    }
                    Msg::Snooze(secs) => {
                        log(format!("snooze_scheduled secs={secs}"));
                        let tx = tx_msgs.clone();
                        let bg = cx.background_executor().clone();
                        let bg_for_timer = bg.clone();
                        bg.spawn(async move {
                            bg_for_timer.timer(Duration::from_secs(secs)).await;
                            let _ = tx.send(Msg::Trigger).await;
                        })
                        .detach();
                    }
                    Msg::Quit => {
                        log("quit_requested");
                        cx.update(|cx| cx.quit());
                        break;
                    }
                }
            }
        })
        .detach();

        // 任务 2：周期提醒（默认 20 分钟）
        let tx_timer = tx.clone();
        cx.spawn(async move |cx: &mut AsyncApp| {
            let mut round: u64 = 0;
            loop {
                cx.background_executor().timer(config.interval).await;
                round += 1;
                log(format!("interval_elapsed round={round}"));
                let tx = tx_timer.clone();
                cx.update(|cx| open_eye_rest(cx, config, tx));
            }
        })
        .detach();
    });

    log("gpui_app_exited");
}
