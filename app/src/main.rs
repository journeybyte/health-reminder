#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! health-reminder —— 轻量健康提醒助手（Rust + GPUI 原生桌面应用）
//!
//! 结构：
//! - 托盘线程（tray-icon + Win32 消息泵）与 UI 线程通过 async_channel 通信；
//! - 调度器任务每秒 tick：读键鼠空闲时长，空闲超过阈值就暂停计时、回来后重置全部计时；
//!   到期且当前没有卡片开着时，弹出一张提醒卡片（护眼 / 喝水 / 久坐）；
//! - 设置窗口可改三档提醒的开关 / 间隔等，改完即存 `%APPDATA%\health-reminder\config.json`。

mod assets;
mod card;
mod config;
mod main_window;
mod platform;
mod reminder;

use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, AsyncApp, Bounds, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, point, prelude::*, px, size,
};
use gpui_platform::application;
use tray_icon::{
    Icon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuEventHandler, MenuItem, PredefinedMenuItem},
};
#[cfg(windows)]
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

use card::ReminderCard;
use config::Config;
use main_window::MainView;
use reminder::{ALL_KINDS, Kind};

// ---------------------------------------------------------------------------
// 日志：写日志文件（默认 %TEMP%\health-reminder.log），行首带距进程启动的秒数
// ---------------------------------------------------------------------------

static START: OnceLock<Instant> = OnceLock::new();
static LOG_FILE: OnceLock<Mutex<Option<File>>> = OnceLock::new();

pub fn log(msg: impl AsRef<str>) {
    let elapsed = START.get_or_init(Instant::now).elapsed();
    let line = format!("[+{:>8.3}s] {}", elapsed.as_secs_f64(), msg.as_ref());
    if let Some(lock) = LOG_FILE.get() {
        if let Ok(mut guard) = lock.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = writeln!(file, "{line}");
                let _ = file.flush();
            }
        }
    } else {
        // 日志文件还没初始化时（比如读配置出错）至少打印到控制台
        println!("{line}");
    }
}

// ---------------------------------------------------------------------------
// 共享状态：调度器任务与卡片 / 设置视图都通过 Rc<RefCell<AppState>> 读写（都在 UI 线程）
// ---------------------------------------------------------------------------

pub struct AppState {
    pub config: Config,
    /// 每种提醒的“下次到期时间”，下标见 Kind::index()
    pub next_due: [Instant; 3],
    /// 当前正打开的提醒卡片（同一时间最多一张）：`Some(kind)` = 该类卡片正在显示。
    /// 卡片显示期间所有倒计时暂停（主页面显示“提醒中…”/“暂停中”），
    /// 直到卡片关闭（完成 / 推迟 / 护眼倒计时结束）才按结果重新开始计时。
    pub popup: Option<Kind>,
    /// 卡片打开的时刻：暂停期间以它作时间基准，关闭时用它算暂停了多久
    pub popup_since: Option<Instant>,
    /// 主页面窗口是否开着
    pub main_open: bool,
    /// 主页面窗口的原生 HWND（0 = 没有）；窗口已开着时托盘再点一次，用它把窗口提到前台（Windows 用）
    pub main_hwnd: isize,
    /// 主页面窗口的 GPUI 句柄；窗口已开着时托盘再点一次，用它把窗口提到前台（macOS 用）
    pub main_window: Option<AnyWindowHandle>,
    /// 键鼠空闲超过阈值时暂停计时
    pub idle_paused: bool,
}

impl AppState {
    pub fn new(config: Config) -> Self {
        let now = Instant::now();
        let mut s = Self {
            config,
            next_due: [now; 3],
            popup: None,
            popup_since: None,
            main_open: false,
            main_hwnd: 0,
            main_window: None,
            idle_paused: false,
        };
        s.reschedule_all();
        s
    }

    /// 是否有提醒卡片正开着
    pub fn popup_open(&self) -> bool {
        self.popup.is_some()
    }

    /// 按当前配置把三种提醒的到期时间都重置为“现在 + 各自间隔”。
    /// 如果卡片正开着：暂停的起点也挪到现在（重置后从这一刻重新开始暂停）。
    pub fn reschedule_all(&mut self) {
        let now = Instant::now();
        for k in ALL_KINDS {
            self.next_due[k.index()] = now + Duration::from_secs(k.interval_secs(&self.config));
        }
        if self.popup.is_some() {
            self.popup_since = Some(now);
        }
    }

    /// 单独把某类提醒的到期时间设为“现在 + after”。
    pub fn reschedule(&mut self, kind: Kind, after: Duration) {
        self.next_due[kind.index()] = Instant::now() + after;
    }

    /// 弹出提醒时调用：占住“当前卡片”标记并记下打开时刻。
    /// 这里**不动** next_due —— 卡片开着期间倒计时是暂停的，关闭时才重新定时间。
    pub fn open_popup(&mut self, kind: Kind) {
        self.popup = Some(kind);
        self.popup_since = Some(Instant::now());
    }

    /// 关闭卡片：清掉“当前卡片”标记，并把其它两档的 next_due 顺延“卡片开着的时长”
    /// （暂停期间不流逝）。本档的下次时间由调用方按关闭原因另行设置。
    pub fn close_popup(&mut self, kind: Kind) -> Duration {
        let elapsed = self
            .popup_since
            .take()
            .map(|t| t.elapsed())
            .unwrap_or_default();
        self.popup = None;
        for k in ALL_KINDS {
            if k != kind {
                self.next_due[k.index()] += elapsed;
            }
        }
        elapsed
    }

    /// 设置页保存后：更新配置并重排全部计时。
    pub fn apply_config(&mut self, config: Config) {
        self.config = config;
        self.reschedule_all();
    }
}

// ---------------------------------------------------------------------------
// 托盘线程 -> UI 线程的消息
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum Msg {
    /// 立即弹出某类提醒（托盘菜单里的“测试”项）
    Trigger(Kind),
    /// 打开主页面
    OpenMain,
    Quit,
}

// ---------------------------------------------------------------------------
// 托盘图标：由 tools/icon-gen 从 assets/brand/icon.svg 光栅化出的直通 RGBA
// （Windows 32x32；macOS 菜单栏 22x22）
// ---------------------------------------------------------------------------

fn make_tray_icon() -> Icon {
    #[cfg(windows)]
    {
        // 4096 字节 = 32 * 32 * 4（RGBA），编译期嵌入
        const TRAY_RGBA: &[u8] = include_bytes!("../assets/brand/tray-32.rgba");
        Icon::from_rgba(TRAY_RGBA.to_vec(), 32, 32).expect("托盘图标 RGBA 不合法")
    }
    #[cfg(target_os = "macos")]
    {
        // 1936 字节 = 22 * 22 * 4（RGBA）：macOS 菜单栏图标按点（pt）渲染
        const TRAY_RGBA: &[u8] = include_bytes!("../assets/brand/tray-22.rgba");
        Icon::from_rgba(TRAY_RGBA.to_vec(), 22, 22).expect("托盘图标 RGBA 不合法")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        const TRAY_RGBA: &[u8] = include_bytes!("../assets/brand/tray-32.rgba");
        Icon::from_rgba(TRAY_RGBA.to_vec(), 32, 32).expect("托盘图标 RGBA 不合法")
    }
}

/// 组装托盘图标 + 菜单 + 事件处理（Windows / macOS 共用）。
fn build_tray(tx: async_channel::Sender<Msg>) -> tray_icon::TrayIcon {
    let menu = Menu::new();
    let item_main = MenuItem::with_id("main", "打开主页面", true, None);
    let item_eye = MenuItem::with_id("test_eye", "立即护眼（测试）", true, None);
    let item_water = MenuItem::with_id("test_water", "立即喝水（测试）", true, None);
    let item_stand = MenuItem::with_id("test_stand", "立即起身（测试）", true, None);
    let item_quit = MenuItem::with_id("quit", "退出", true, None);
    menu.append_items(&[
        &item_main,
        &PredefinedMenuItem::separator(),
        &item_eye,
        &item_water,
        &item_stand,
        &PredefinedMenuItem::separator(),
        &item_quit,
    ])
    .expect("组装托盘菜单失败");

    let builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("健康提醒")
        .with_icon(make_tray_icon());
    // Windows：左键单击托盘图标直接打开主页面（默认左键会弹菜单，这里关掉；右键仍然弹菜单）。
    // macOS：保持系统惯例 —— 单击菜单栏图标弹菜单（菜单里有「打开主页面」）。
    #[cfg(windows)]
    let builder = builder.with_menu_on_left_click(false);
    let tray = builder.build().expect("创建托盘图标失败");

    #[cfg(windows)]
    let tx_click = tx.clone(); // 左键单击托盘要用；剩下的 tx 给菜单事件闭包
    let handler: MenuEventHandler = std::sync::Arc::new(move |event: MenuEvent| {
        let msg = match event.id().0.as_str() {
            "main" => Some(Msg::OpenMain),
            "test_eye" => Some(Msg::Trigger(Kind::Eye)),
            "test_water" => Some(Msg::Trigger(Kind::Water)),
            "test_stand" => Some(Msg::Trigger(Kind::Stand)),
            "quit" => Some(Msg::Quit),
            _ => None,
        };
        if let Some(msg) = msg {
            let _ = tx.send_blocking(msg);
        }
    });
    MenuEvent::set_event_handler(Some(handler));

    // Windows：托盘图标左键单击（松开时触发）→ 打开主页面 / 已打开则提到前台
    #[cfg(windows)]
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            log("tray_left_click");
            let _ = tx_click.send_blocking(Msg::OpenMain);
        }
    }));

    tray
}

/// Windows：在独立线程创建托盘图标，并维持 Win32 消息循环（tray-icon 在 Windows 上的要求）。
#[cfg(windows)]
fn spawn_tray(tx: async_channel::Sender<Msg>) {
    std::thread::Builder::new()
        .name("tray".into())
        .spawn(move || {
            let tray = build_tray(tx);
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

/// macOS：托盘必须在主线程创建 —— 直接在 `application().run` 的主线程回调里建（见 main）。
#[cfg(target_os = "macos")]
fn spawn_tray(tx: async_channel::Sender<Msg>) {
    let tray = build_tray(tx);
    log("tray_ready");
    // 托盘要跟着进程活到退出：泄漏这个句柄（进程退出时由系统回收）
    std::mem::forget(tray);
}

// ---------------------------------------------------------------------------
// 提醒卡片窗口：主屏右下角、无边框、置顶、不抢焦点、透明背景
// ---------------------------------------------------------------------------

const CARD_W: f32 = 396.0;
const CARD_H: f32 = 150.0;
const SCREEN_MARGIN: f32 = 24.0;
const TASKBAR_ALLOWANCE: f32 = 56.0;

pub(crate) fn open_reminder(cx: &mut App, kind: Kind, state: Rc<RefCell<AppState>>) {
    let Some(display) = cx.primary_display().or_else(|| cx.displays().into_iter().next()) else {
        log("popup_skipped reason=no_display");
        // 没有屏幕可用：撤销“当前卡片”标记，并把这一档推到下一个间隔，避免每秒重试
        let mut s = state.borrow_mut();
        let secs = kind.interval_secs(&s.config);
        s.popup = None;
        s.popup_since = None;
        s.next_due[kind.index()] = Instant::now() + Duration::from_secs(secs);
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
        cx.new(|cx| ReminderCard::new(cx, window, kind, state))
    })
    .detach_and_log_err(cx);

    log(format!("popup_opened kind={}", kind.key()));
}

// ---------------------------------------------------------------------------
// 主页面（MainView：倒计时看板 + 设置合在一页；关闭后隐藏到托盘，不退出进程）
// ---------------------------------------------------------------------------

const MAIN_W: f32 = 480.0;
const MAIN_H: f32 = 840.0;

fn open_main(cx: &mut App, state: Rc<RefCell<AppState>>) {
    if state.borrow().main_open {
        // 已经开着：从托盘再点一次时别再什么都不做，把窗口还原 / 提到前台
        #[cfg(windows)]
        {
            let hwnd = state.borrow().main_hwnd;
            let ok = platform::bring_to_front(hwnd);
            log(format!("main_brought_to_front ok={ok}"));
        }
        #[cfg(target_os = "macos")]
        {
            let handle = state.borrow().main_window;
            let mut ok = false;
            if let Some(h) = handle {
                // 先把整个 app 激活到前台，再让主页面窗口订单到最前（最小化的窗口会被还原）
                cx.activate(true);
                ok = h
                    .update(cx, |_view, window, _cx| window.activate_window())
                    .is_ok();
            }
            log(format!("main_brought_to_front ok={ok}"));
        }
        return;
    }
    let bounds = Bounds::centered(None, size(px(MAIN_W), px(MAIN_H)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("健康提醒".into()),
            ..Default::default()
        }),
        window_background: WindowBackgroundAppearance::Opaque,
        focus: true,
        show: true,
        kind: WindowKind::Normal,
        is_resizable: false,
        is_minimizable: true,
        ..Default::default()
    };
    state.borrow_mut().main_open = true;
    let st = state.clone();
    cx.open_window(options, move |window, cx| {
        // 记下窗口句柄：窗口已经开着时，托盘再点一次用它把主页面提到前台
        {
            let mut s = st.borrow_mut();
            s.main_hwnd = platform::window_hwnd(window); // Windows：HWND
            s.main_window = Some(window.window_handle()); // macOS：GPUI 窗口句柄
        }
        cx.new(|cx| MainView::new(cx, st))
    })
    .detach_and_log_err(cx);
    log("main_opened");
}

// ---------------------------------------------------------------------------
// 命令行参数（--xxx-sec 仅调试用，不写回配置文件）
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Args {
    log_path: Option<PathBuf>,
    hidden: bool,
    autostart: bool,
    eye_sec: Option<u64>,
    water_sec: Option<u64>,
    stand_sec: Option<u64>,
    countdown: Option<u32>,
    snooze: Option<u64>,
    idle_sec: Option<u64>,
}

fn parse_args() -> Args {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--log" => a.log_path = it.next().map(PathBuf::from),
            "--hidden" => a.hidden = true,
            "--eye-sec" => a.eye_sec = it.next().and_then(|v| v.parse().ok()),
            "--water-sec" => a.water_sec = it.next().and_then(|v| v.parse().ok()),
            "--stand-sec" => a.stand_sec = it.next().and_then(|v| v.parse().ok()),
            "--countdown" => a.countdown = it.next().and_then(|v| v.parse().ok()),
            "--snooze" => a.snooze = it.next().and_then(|v| v.parse().ok()),
            "--idle-sec" => a.idle_sec = it.next().and_then(|v| v.parse().ok()),
            "--autostart" => a.autostart = true, // 开机自启时系统会带这个参数：只驻留托盘，不弹主页面
            "--help" | "-h" => {
                println!(
                    "用法: health-reminder [--hidden] [--log 文件] [--eye-sec 秒] [--water-sec 秒] [--stand-sec 秒] [--countdown 秒] [--snooze 秒] [--idle-sec 秒]"
                );
                std::process::exit(0);
            }
            other => eprintln!("未知参数: {other}"),
        }
    }
    a
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

fn main() {
    let _ = START.set(Instant::now());
    let args = parse_args();

    // 日志文件
    let log_path = args
        .log_path
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join("health-reminder.log"));
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&log_path)
        .ok();
    let _ = LOG_FILE.set(Mutex::new(file));

    // 单实例：拿不到锁说明已经开着一个，直接退出
    let Some(_instance_lock) = platform::acquire_single_instance() else {
        log("another_instance_running exit");
        return;
    };

    // 配置 = 文件 + 命令行调试覆盖
    let mut config = Config::load();
    if let Some(v) = args.eye_sec {
        config.dev_eye_sec = Some(v.max(1));
    }
    if let Some(v) = args.water_sec {
        config.dev_water_sec = Some(v.max(1));
    }
    if let Some(v) = args.stand_sec {
        config.dev_stand_sec = Some(v.max(1));
    }
    if let Some(v) = args.countdown {
        config.dev_countdown_sec = Some(v.max(1));
    }
    if let Some(v) = args.snooze {
        config.dev_snooze_sec = Some(v.max(1));
    }
    if let Some(v) = args.idle_sec {
        config.dev_idle_sec = Some(v.max(1));
    }

    log(format!(
        "process_start config={} eye={}/{}m cd={}s water={}/{}m stand={}/{}m snooze={}s idle_reset={}s autostart={}",
        Config::config_path().display(),
        config.eye_enabled,
        config.eye_interval_min,
        config.eye_countdown(),
        config.water_enabled,
        config.water_interval_min,
        config.stand_enabled,
        config.stand_interval_min,
        config.snooze_secs(),
        config.idle_reset_secs(),
        platform::autostart_enabled(),
    ));

    let (tx, rx) = async_channel::unbounded::<Msg>();

    let state = Rc::new(RefCell::new(AppState::new(config)));
    // 默认启动即打开主页面；--hidden / --autostart 时只驻留托盘
    let open_main_on_start = !args.hidden && !args.autostart;

    // 托盘应用：最后一个窗口关闭后不能自动退出（默认 QuitMode 会在最后一个窗口关闭时结束进程）
    application()
        // 内嵌 SVG 图标资源（主页面徽标 / 提醒卡片图标）
        .with_assets(assets::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut App| {
            log("gpui_app_launching");

            // 托盘图标：Windows 会另起线程跑消息泵；macOS 必须在主线程创建，所以在这里调用
            spawn_tray(tx);

            // 任务 1：消费托盘消息（立即测试 / 打开设置 / 退出）
            let rx = rx.clone();
            let st_msgs = state.clone();
            cx.spawn(async move |cx: &mut AsyncApp| {
                while let Ok(msg) = rx.recv().await {
                    match msg {
                        Msg::Trigger(kind) => {
                            let opened = {
                                let mut s = st_msgs.borrow_mut();
                                if s.popup_open() {
                                    false
                                } else {
                                    s.open_popup(kind);
                                    true
                                }
                            };
                            if opened {
                                let st = st_msgs.clone();
                                cx.update(|cx| open_reminder(cx, kind, st));
                            } else {
                                log("popup_skipped reason=already_open");
                            }
                        }
                        Msg::OpenMain => {
                            let st = st_msgs.clone();
                            cx.update(|cx| open_main(cx, st));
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

            // 任务 2：每秒 tick 的调度器
            let st_sched = state.clone();
            cx.spawn(async move |cx: &mut AsyncApp| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let idle = platform::idle_secs();
                    let now = Instant::now();
                    let mut due: Option<Kind> = None;

                    {
                        let mut s = st_sched.borrow_mut();
                        let idle_limit = s.config.idle_reset_secs();
                        if idle >= idle_limit {
                            // 键鼠空闲超阈值：算“离开”，暂停计时
                            if !s.idle_paused {
                                s.idle_paused = true;
                                log(format!("idle_paused idle_secs={idle}"));
                            }
                        } else if s.idle_paused {
                            // 人回来了：重置全部计时，重新开始算
                            s.idle_paused = false;
                            s.reschedule_all();
                            log(format!("idle_resumed idle_secs={idle} reset_all"));
                        } else if !s.popup_open() {
                            if let Some(k) = ALL_KINDS
                                .into_iter()
                                .find(|k| k.enabled(&s.config) && now >= s.next_due[k.index()])
                            {
                                s.open_popup(k);
                                due = Some(k);
                            }
                        }
                    }

                    if let Some(kind) = due {
                        log(format!("interval_elapsed kind={}", kind.key()));
                        let st = st_sched.clone();
                        cx.update(|cx| open_reminder(cx, kind, st));
                    }
                }
            })
            .detach();

            // 启动即打开主页面（--hidden / --autostart 时跳过）
            if open_main_on_start {
                let st = state.clone();
                open_main(cx, st);
            }
        });

    log("gpui_app_exited");
}
