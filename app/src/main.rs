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
mod i18n;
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
    AnyWindowHandle, App, AsyncApp, Bounds, Pixels, Size, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, point, prelude::*, px,
    size,
};
use gpui_platform::application;
use tray_icon::{
    Icon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuEventHandler, MenuItem, PredefinedMenuItem},
};
#[cfg(any(windows, target_os = "macos"))]
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

use card::ReminderCard;
use config::Config;
use i18n::{Lang, Language};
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
        if let Ok(mut guard) = lock.lock()
            && let Some(file) = guard.as_mut()
        {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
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
    /// 通知托盘线程重建菜单 / 更新提示文案（Windows：托盘在独立线程，通过 channel 通知；
    /// macOS 托盘本来就在主线程，直接改，不需要这个字段）
    #[cfg(windows)]
    pub tray_lang_tx: Option<async_channel::Sender<Lang>>,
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
            #[cfg(windows)]
            tray_lang_tx: None,
        };
        s.reschedule_all();
        s
    }

    /// 切换界面语言（主页面点选语言时调用）：只改语言相关配置，**不重排计时**。
    /// 同时清掉 `--lang` 调试覆盖，让用户的选择真正生效。返回解析后的实际语言。
    pub fn set_language(&mut self, language: Language) -> Lang {
        self.config.dev_lang = None;
        self.config.language = language;
        self.config.lang()
    }

    /// 是否有提醒卡片正开着
    pub fn popup_open(&self) -> bool {
        self.popup.is_some()
    }

    /// 到期判定：卡片没开着时，按 `ALL_KINDS` 固定顺序取第一个「已启用且已到期」的提醒。
    /// 卡片开着期间倒计时暂停，直接返回 `None`（空闲暂停由调度器在调用前处理）。
    pub fn due_kind(&self, now: Instant) -> Option<Kind> {
        if self.popup_open() {
            return None;
        }
        ALL_KINDS
            .into_iter()
            .find(|k| k.enabled(&self.config) && now >= self.next_due[k.index()])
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

/// 按语言组装托盘菜单（菜单项 id 固定，切换语言后重建菜单时事件处理不用动）。
fn build_tray_menu(lang: Lang) -> Menu {
    let t = lang.t();
    let menu = Menu::new();
    let item_main = MenuItem::with_id("main", t.tray_open_main, true, None);
    let item_eye = MenuItem::with_id("test_eye", t.tray_test_eye, true, None);
    let item_water = MenuItem::with_id("test_water", t.tray_test_water, true, None);
    let item_stand = MenuItem::with_id("test_stand", t.tray_test_stand, true, None);
    let item_quit = MenuItem::with_id("quit", t.tray_quit, true, None);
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
    menu
}

/// 切换语言后刷新托盘：重建菜单 + 更新 tooltip。
fn tray_set_language(tray: &tray_icon::TrayIcon, lang: Lang) {
    tray.set_menu(Some(Box::new(build_tray_menu(lang))));
    let _ = tray.set_tooltip(Some(lang.t().app_title));
}

/// 组装托盘图标 + 菜单 + 事件处理（Windows / macOS 共用）。
/// 两个平台的交互一致：左键单击图标直接打开主页面（不弹菜单），右键弹菜单。
/// 关掉 `menu_on_left_click` 后，左键单击会落到 `TrayIconEvent::Click`（Left + Up），
/// 和 Windows 托盘走同一条 `Msg::OpenMain` 路径；macOS 上不会再被菜单拦住。
fn build_tray(tx: async_channel::Sender<Msg>, lang: Lang) -> tray_icon::TrayIcon {
    let builder = TrayIconBuilder::new()
        .with_menu(Box::new(build_tray_menu(lang)))
        .with_tooltip(lang.t().app_title)
        .with_icon(make_tray_icon())
        // 左键单击要直接打开主页面而不是弹菜单；右键（macOS 上含 Control+单击）仍然弹菜单
        .with_menu_on_left_click(false);
    let tray = builder.build().expect("创建托盘图标失败");

    #[cfg(any(windows, target_os = "macos"))]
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

    // 左键单击托盘 / 菜单栏图标（松开时触发）→ 打开主页面 / 已打开则提到前台
    #[cfg(any(windows, target_os = "macos"))]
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

/// 语言切换后让托盘菜单 / tooltip 立即跟着变（主页面点选语言时调用）。
/// - Windows：托盘线程持有托盘图标，发命令过去让它重建菜单（见 `spawn_tray`）；
/// - macOS：托盘在主线程的 `MAC_TRAY` 里，直接 set_menu。
pub fn set_tray_language(state: &AppState, lang: Lang) {
    #[cfg(windows)]
    {
        if let Some(tx) = &state.tray_lang_tx {
            let _ = tx.send_blocking(lang);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = state; // macOS 不需要经过 state，直接改主线程上的托盘
        macos_tray_set_language(lang);
    }
}

/// Windows：在独立线程创建托盘图标，并维持 Win32 消息循环（tray-icon 在 Windows 上的要求）。
/// 消息泵改用 `PeekMessage` 非阻塞轮询，顺便消费语言切换命令 `lang_rx`（25ms 一轮，开销可忽略）。
#[cfg(windows)]
fn spawn_tray(tx: async_channel::Sender<Msg>, lang: Lang, lang_rx: async_channel::Receiver<Lang>) {
    std::thread::Builder::new()
        .name("tray".into())
        .spawn(move || {
            let tray = build_tray(tx, lang);
            log("tray_ready");

            use windows::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WM_QUIT,
            };
            'pump: loop {
                // 1) 处理语言切换命令：重建托盘菜单 + tooltip
                while let Ok(new_lang) = lang_rx.try_recv() {
                    tray_set_language(&tray, new_lang);
                    log(format!("tray_language lang={}", new_lang.key()));
                }
                // 2) 手动 pump 本线程消息队列（托盘隐藏窗口的消息都靠它分发）
                let mut quit = false;
                unsafe {
                    let mut msg: MSG = std::mem::zeroed();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        if msg.message == WM_QUIT {
                            quit = true;
                            break;
                        }
                        let _ = TranslateMessage(&msg);
                        let _ = DispatchMessageW(&msg);
                    }
                }
                if quit {
                    break 'pump;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            drop(tray);
            log("tray_thread_exit");
        })
        .expect("启动托盘线程失败");
}

// macOS：托盘必须在主线程创建 —— 直接在 `application().run` 的主线程回调里建（见 main）。
// 句柄存在线程局部变量里（`TrayIcon` 内部是 Rc，不是 Send），切换语言时直接 `set_menu`。
#[cfg(target_os = "macos")]
thread_local! {
    static MAC_TRAY: RefCell<Option<tray_icon::TrayIcon>> = const { RefCell::new(None) };
}

#[cfg(target_os = "macos")]
fn spawn_tray(tx: async_channel::Sender<Msg>, lang: Lang) {
    let tray = build_tray(tx, lang);
    log("tray_ready");
    MAC_TRAY.with(|slot| *slot.borrow_mut() = Some(tray));
}

#[cfg(target_os = "macos")]
fn macos_tray_set_language(lang: Lang) {
    MAC_TRAY.with(|slot| {
        if let Some(tray) = slot.borrow().as_ref() {
            tray_set_language(tray, lang);
        }
    });
    log(format!("tray_language lang={}", lang.key()));
}

// ---------------------------------------------------------------------------
// 提醒卡片窗口：主屏右下角、无边框、置顶、不抢焦点、透明背景
// ---------------------------------------------------------------------------

const CARD_W: f32 = 396.0;
const CARD_H: f32 = 150.0;
const SCREEN_MARGIN: f32 = 24.0;

pub(crate) fn open_reminder(cx: &mut App, kind: Kind, state: Rc<RefCell<AppState>>) {
    let Some(display) = cx
        .primary_display()
        .or_else(|| cx.displays().into_iter().next())
    else {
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
    // 用 visible_bounds（工作区，已扣掉任务栏 / Dock）而不是整屏 bounds，不再猜任务栏高度；
    // 屏幕极小时至少保证卡片左上角不跑出工作区
    let visible = display.visible_bounds();
    let origin = point(
        (visible.right() - win_size.width - margin).max(visible.left()),
        (visible.bottom() - win_size.height - margin).max(visible.top()),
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
const MAIN_H: f32 = 878.0;
/// 窗口标题栏 + 边框在客户区之外占用的高度预留（逻辑像素）：
/// 按工作区裁剪客户区高度时要扣掉它，否则外框会超出屏幕（标题栏贴顶、底部被任务栏遮住）
const WINDOW_FRAME_ALLOWANCE: f32 = 40.0;
/// 窗口外框与显示器可用工作区边缘的最小留白
const SCREEN_EDGE_GAP: f32 = 8.0;

/// 把主窗口客户区尺寸限制在显示器可用工作区内（扣掉外框预留与两侧留白）。
/// 屏幕够大时保持 MAIN_W×MAIN_H 不变；高度不够（低分辨率 / 高 DPI 缩放）时压矮窗口，
/// 由主页面内容区的纵向滚动兜底，避免底部设置被任务栏或屏幕边缘遮挡。
fn fit_main_window_size(preferred: Size<Pixels>, visible: Size<Pixels>) -> Size<Pixels> {
    let max_w = (visible.width - px(SCREEN_EDGE_GAP * 2.0)).max(px(1.0));
    let max_h = (visible.height - px(WINDOW_FRAME_ALLOWANCE + SCREEN_EDGE_GAP * 2.0)).max(px(1.0));
    size(preferred.width.min(max_w), preferred.height.min(max_h))
}

/// 主页面存活期间按窗口所在显示器的工作区重新适配尺寸（主页面每秒定时刷新时调用）。
/// 运行中改分辨率 / 系统缩放、或把窗口拖到另一块屏后也能自动收回，底部不被遮挡。
pub(crate) fn fit_main_window_to_display(window: &mut Window, cx: &App) {
    let Some(display) = window.display(cx) else {
        return;
    };
    let target = fit_main_window_size(size(px(MAIN_W), px(MAIN_H)), display.visible_bounds().size);
    let current = window.viewport_size();
    // 高 DPI 下物理像素取整会让逻辑尺寸有 1px 内的误差，差值超过 1px 才真正调整，避免每秒抖动
    if (current.width - target.width).abs() > px(1.0)
        || (current.height - target.height).abs() > px(1.0)
    {
        window.resize(target);
        log(format!(
            "main_refit size={:.0}x{:.0}",
            target.width.as_f32(),
            target.height.as_f32()
        ));
    }
}

/// 主页面当前是否真的还开着：`main_open` 为 true 且窗口句柄仍在 GPUI 的窗口表里才算数。
/// 不能只看 `main_open`：窗口被系统直接关掉、创建失败、或者实体释放回调晚于托盘点击时，
/// `main_open` 可能还是 true 而窗口句柄已经失效（macOS 隐藏到菜单栏后再点图标就会撞上），
/// 这时必须当“没开”处理，重新建窗，否则会一直走“提到前台”分支、表现成点了没反应。
fn live_main_window(cx: &App, state: &Rc<RefCell<AppState>>) -> Option<AnyWindowHandle> {
    let s = state.borrow();
    if !s.main_open {
        return None;
    }
    let handle = s.main_window?;
    cx.windows()
        .iter()
        .any(|w| w.window_id() == handle.window_id())
        .then_some(handle)
}

fn open_main(cx: &mut App, state: Rc<RefCell<AppState>>) {
    if let Some(handle) = live_main_window(cx, &state) {
        let _ = handle; // 非 macOS 平台只用 state 里的 main_hwnd，这里统一消掉未使用告警
        // 已经开着：从托盘 / 菜单栏再点一次时别再什么都不做，把窗口还原 / 提到前台
        #[cfg(windows)]
        {
            let hwnd = state.borrow().main_hwnd;
            let ok = platform::bring_to_front(hwnd);
            log(format!("main_brought_to_front ok={ok}"));
        }
        #[cfg(target_os = "macos")]
        {
            // 先把整个 app 激活到前台，再让主页面窗口订到最前（最小化的窗口会被还原）
            cx.activate(true);
            let ok = handle
                .update(cx, |_view, window, _cx| window.activate_window())
                .is_ok();
            log(format!("main_brought_to_front ok={ok}"));
        }
        return;
    }

    // 状态过期（main_open 还亮着但窗口已经不在了）：先复位，再按“新建窗口”继续，
    // 避免窗口关掉后从托盘 / 菜单栏点图标一直打不开
    {
        let mut s = state.borrow_mut();
        if s.main_open || s.main_hwnd != 0 || s.main_window.is_some() {
            s.main_open = false;
            s.main_hwnd = 0;
            s.main_window = None;
            log("main_state_stale_reset");
        }
    }

    let display = cx
        .primary_display()
        .or_else(|| cx.displays().into_iter().next());
    let preferred = size(px(MAIN_W), px(MAIN_H));
    // 工作区不够高时压到工作区内，内容区可纵向滚动（见 MainView 的滚动容器）
    let win_size = display
        .as_ref()
        .map(|d| fit_main_window_size(preferred, d.visible_bounds().size))
        .unwrap_or(preferred);
    let display_id = display.as_ref().map(|d| d.id());
    let bounds = Bounds::centered(display_id, win_size, cx);
    // 窗口标题栏文案按当前界面语言取
    let title = state.borrow().config.lang().t().app_title;
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id,
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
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
    // macOS：从菜单栏 / Dock 重新打开时 app 往往不在前台，先激活再建窗，
    // 新窗口才会成为 key window 并盖在其它应用上面（否则窗口建出来可能被压在后面，看着像没打开）
    #[cfg(target_os = "macos")]
    cx.activate(true);
    let st = state.clone();
    cx.open_window(options, move |window, cx| {
        // 记下窗口句柄：窗口已经开着时，托盘再点一次用它把主页面提到前台
        {
            let mut s = st.borrow_mut();
            s.main_hwnd = platform::window_hwnd(window); // Windows：HWND
            s.main_window = Some(window.window_handle()); // macOS：GPUI 窗口句柄
        }
        cx.new(|cx| MainView::new(window, cx, st))
    })
    .detach_and_log_err(cx);
    log(format!(
        "main_opened size={:.0}x{:.0}",
        win_size.width.as_f32(),
        win_size.height.as_f32()
    ));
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
    lang: Option<Language>,
}

fn parse_args() -> Args {
    parse_args_from(std::env::args().skip(1))
}

/// 参数解析本体：与 `std::env::args()` 解耦，便于单元测试。
fn parse_args_from<I>(args: I) -> Args
where
    I: IntoIterator<Item = String>,
{
    let mut a = Args::default();
    let mut it = args.into_iter();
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
            // 临时指定界面语言（不写回配置）：zh / en / auto
            "--lang" => {
                let v = it.next().unwrap_or_default();
                match v.to_ascii_lowercase().as_str() {
                    "zh" | "zh-cn" | "zh-hans" => a.lang = Some(Language::Zh),
                    "en" | "en-us" => a.lang = Some(Language::En),
                    "auto" => a.lang = Some(Language::Auto),
                    other => eprintln!("--lang 只支持 zh / en / auto，收到: {other}"),
                }
            }
            "--autostart" => a.autostart = true, // 开机自启时系统会带这个参数：只驻留托盘，不弹主页面
            "--help" | "-h" => {
                println!(
                    "用法: health-reminder [--hidden] [--log 文件] [--lang zh|en|auto] [--eye-sec 秒] [--water-sec 秒] [--stand-sec 秒] [--countdown 秒] [--snooze 秒] [--idle-sec 秒]"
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
    if let Some(l) = args.lang {
        config.dev_lang = Some(l);
    }

    log(format!(
        "process_start config={} lang={}({}) eye={}/{}m cd={}s water={}/{}m stand={}/{}m snooze={}s idle_reset={}s autostart={}",
        Config::config_path().display(),
        config.language.key(),
        config.lang().key(),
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
    // 托盘线程（Windows）接收语言切换命令的 channel
    #[cfg(windows)]
    let (tray_lang_tx, tray_lang_rx) = async_channel::unbounded::<Lang>();

    let initial_lang = config.lang();
    let state = Rc::new(RefCell::new(AppState::new(config)));
    #[cfg(windows)]
    {
        state.borrow_mut().tray_lang_tx = Some(tray_lang_tx);
    }
    // 默认启动即打开主页面；--hidden / --autostart 时只驻留托盘
    let open_main_on_start = !args.hidden && !args.autostart;

    // 托盘应用：最后一个窗口关闭后不能自动退出（默认 QuitMode 会在最后一个窗口关闭时结束进程）
    let app = application()
        // 内嵌 SVG 图标资源（主页面徽标 / 提醒卡片图标）
        .with_assets(assets::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit);
    // macOS：按 Info.plist 里 LSUIElement=true 的意图做成“只驻留顶部状态栏”的应用——
    // GPUI 默认会把激活策略设成 Regular（Dock 里出现图标、Cmd+Tab 能切到、带应用菜单栏），
    // 这里显式用 Headless（在 macOS 上等价于 Accessory）：不占 Dock 图标、不留应用菜单栏，
    // 主窗口照常创建，关掉后只剩顶部状态栏的小 logo；
    // 因此也从托盘打开窗口时都要先 activate(true)（见 open_main），否则窗口拿不到焦点。
    #[cfg(target_os = "macos")]
    let app = app.with_windowing(gpui::WindowingRequest::Headless);
    // macOS：再次从 Finder 打开应用（无可见窗口时系统会发 reopen）时重新打开主页面。
    // Accessory 模式下没有 Dock 图标，这里主要兜底“应用已在运行、用户又双击了一次”的场景；
    // GPUI 默认不注册 reopen 回调，没有它系统发来的 reopen 事件会被直接忽略。
    #[cfg(target_os = "macos")]
    {
        let st_reopen = state.clone();
        app.on_reopen(move |cx: &mut App| {
            log("app_reopen");
            open_main(cx, st_reopen.clone());
        });
    }
    app.run(move |cx: &mut App| {
        log("gpui_app_launching");

        // 托盘图标：Windows 会另起线程跑消息泵；macOS 必须在主线程创建，所以在这里调用
        #[cfg(windows)]
        spawn_tray(tx, initial_lang, tray_lang_rx);
        #[cfg(target_os = "macos")]
        spawn_tray(tx, initial_lang);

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
                    } else if let Some(k) = s.due_kind(now) {
                        s.open_popup(k);
                        due = Some(k);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Args {
        parse_args_from(args.iter().map(|s| s.to_string()))
    }

    // ---- CLI 参数解析 ----

    #[test]
    fn parse_args_defaults_to_all_off() {
        let a = parse(&[]);
        assert!(!a.hidden && !a.autostart);
        assert!(a.log_path.is_none());
        assert!(a.eye_sec.is_none() && a.water_sec.is_none() && a.stand_sec.is_none());
        assert!(a.countdown.is_none() && a.snooze.is_none() && a.idle_sec.is_none());
        assert!(a.lang.is_none());
    }

    #[test]
    fn parse_args_reads_all_flags() {
        let a = parse(&[
            "--log",
            "/tmp/hr.log",
            "--hidden",
            "--autostart",
            "--eye-sec",
            "6",
            "--water-sec",
            "7",
            "--stand-sec",
            "8",
            "--countdown",
            "4",
            "--snooze",
            "9",
            "--idle-sec",
            "3600",
            "--lang",
            "zh",
        ]);
        assert_eq!(a.log_path, Some(PathBuf::from("/tmp/hr.log")));
        assert!(a.hidden);
        assert!(a.autostart);
        assert_eq!(a.eye_sec, Some(6));
        assert_eq!(a.water_sec, Some(7));
        assert_eq!(a.stand_sec, Some(8));
        assert_eq!(a.countdown, Some(4));
        assert_eq!(a.snooze, Some(9));
        assert_eq!(a.idle_sec, Some(3600));
        assert_eq!(a.lang, Some(Language::Zh));
    }

    #[test]
    fn parse_args_ignores_invalid_numbers_and_missing_values() {
        let a = parse(&["--eye-sec", "abc", "--countdown", "-5", "--water-sec"]);
        assert!(a.eye_sec.is_none());
        assert!(a.countdown.is_none());
        assert!(a.water_sec.is_none());
    }

    #[test]
    fn parse_args_lang_is_case_insensitive_with_aliases() {
        assert_eq!(parse(&["--lang", "EN"]).lang, Some(Language::En));
        assert_eq!(parse(&["--lang", "zh-CN"]).lang, Some(Language::Zh));
        assert_eq!(parse(&["--lang", "en-us"]).lang, Some(Language::En));
        assert_eq!(parse(&["--lang", "auto"]).lang, Some(Language::Auto));
        assert_eq!(parse(&["--lang", "fr"]).lang, None);
    }

    #[test]
    fn parse_args_ignores_unknown_flags() {
        let a = parse(&["--unknown", "--hidden"]);
        assert!(a.hidden);
        assert!(a.eye_sec.is_none());
    }

    // ---- AppState 计时状态机 ----

    #[test]
    fn new_schedules_all_kinds_from_config() {
        let s = AppState::new(Config::default());
        assert!(s.popup.is_none());
        assert!(!s.idle_paused);
        assert!(!s.main_open);
        assert!(!s.popup_open());

        let now = Instant::now();
        for k in ALL_KINDS {
            let due_in = s.next_due[k.index()].saturating_duration_since(now);
            let interval = Duration::from_secs(k.interval_secs(&s.config));
            // 允许 1 秒误差（构造到断言之间的耗时）
            assert!(due_in <= interval && due_in + Duration::from_secs(1) >= interval);
        }
    }

    #[test]
    fn open_popup_does_not_touch_next_due() {
        let mut s = AppState::new(Config::default());
        let before = s.next_due;
        s.open_popup(Kind::Eye);
        assert_eq!(s.popup, Some(Kind::Eye));
        assert!(s.popup_open());
        assert!(s.popup_since.is_some());
        assert_eq!(s.next_due, before);
    }

    #[test]
    fn close_popup_defers_other_kinds_by_open_duration() {
        let mut s = AppState::new(Config::default());
        let before = s.next_due;
        s.open_popup(Kind::Water);
        std::thread::sleep(Duration::from_millis(20));
        let elapsed = s.close_popup(Kind::Water);

        assert!(elapsed >= Duration::from_millis(10));
        assert!(!s.popup_open());
        assert!(s.popup_since.is_none());
        // 本档由调用方按关闭原因设置，close_popup 不动它
        assert_eq!(s.next_due[Kind::Water.index()], before[Kind::Water.index()]);
        // 其它两档顺延卡片打开时长
        assert_eq!(
            s.next_due[Kind::Eye.index()],
            before[Kind::Eye.index()] + elapsed
        );
        assert_eq!(
            s.next_due[Kind::Stand.index()],
            before[Kind::Stand.index()] + elapsed
        );
    }

    #[test]
    fn reschedule_all_resets_every_kind_and_reanchors_pause() {
        let mut s = AppState::new(Config::default());
        s.next_due = [Instant::now(); 3]; // 模拟三类都已到期
        s.open_popup(Kind::Stand);
        let old_since = s.popup_since.unwrap();
        std::thread::sleep(Duration::from_millis(15));

        s.reschedule_all();
        let now = Instant::now();
        for k in ALL_KINDS {
            assert!(s.next_due[k.index()] > now, "{} 应重排到未来", k.key());
        }
        // 卡片开着时暂停起点挪到最近一次重置
        assert!(s.popup_since.unwrap() >= old_since);
    }

    #[test]
    fn apply_config_replaces_config_and_reschedules() {
        let mut s = AppState::new(Config::default());
        let cfg = Config {
            eye_interval_min: 1,
            ..Config::default()
        };
        s.apply_config(cfg);

        assert_eq!(s.config.eye_interval_min, 1);
        let now = Instant::now();
        let remaining = s.next_due[Kind::Eye.index()].saturating_duration_since(now);
        assert!(remaining <= Duration::from_secs(60));
        assert!(remaining >= Duration::from_secs(50));
    }

    #[test]
    fn set_language_clears_dev_override_without_rescheduling() {
        let mut s = AppState::new(Config::default());
        s.config.dev_lang = Some(Language::Zh);
        let before = s.next_due;

        let resolved = s.set_language(Language::En);

        assert_eq!(resolved, Lang::En);
        assert_eq!(s.config.language, Language::En);
        assert!(s.config.dev_lang.is_none());
        assert_eq!(s.next_due, before);
    }

    #[test]
    fn due_kind_returns_first_due_enabled_kind_in_order() {
        let mut s = AppState::new(Config::default());
        s.next_due = [Instant::now(); 3]; // 三类全部到期

        // 顺序固定为 Eye → Water → Stand
        assert_eq!(s.due_kind(Instant::now()), Some(Kind::Eye));

        s.config.eye_enabled = false;
        assert_eq!(s.due_kind(Instant::now()), Some(Kind::Water));

        s.config.water_enabled = false;
        s.config.stand_enabled = false;
        assert_eq!(s.due_kind(Instant::now()), None);
    }

    #[test]
    fn due_kind_is_none_when_not_due_or_popup_open() {
        let mut s = AppState::new(Config::default());
        assert_eq!(s.due_kind(Instant::now()), None, "尚未到期不应触发");

        s.next_due = [Instant::now(); 3];
        s.open_popup(Kind::Eye);
        assert_eq!(
            s.due_kind(Instant::now()),
            None,
            "卡片开着期间倒计时暂停，不应再判定到期"
        );
    }

    // ---- 主窗口尺寸自适应 ----

    #[test]
    fn fit_main_window_size_keeps_preferred_when_screen_is_tall_enough() {
        // 1920×1080 @100%：工作区约 1920×1040，480×878 原样放下
        let s = fit_main_window_size(size(px(480.0), px(878.0)), size(px(1920.0), px(1040.0)));
        assert_eq!(s.width, px(480.0));
        assert_eq!(s.height, px(878.0));
    }

    #[test]
    fn fit_main_window_size_shrinks_height_on_low_logical_height() {
        // 1920×1080 @150%：逻辑工作区约 1280×672 → 高度压到 672 - 40(外框) - 16(留白) = 616
        let s = fit_main_window_size(size(px(480.0), px(878.0)), size(px(1280.0), px(672.0)));
        assert_eq!(s.width, px(480.0));
        assert_eq!(s.height, px(616.0));
    }

    #[test]
    fn fit_main_window_size_shrinks_width_when_screen_is_narrow() {
        // 极窄工作区：宽度和高度都按可用空间收窄
        let s = fit_main_window_size(size(px(480.0), px(878.0)), size(px(400.0), px(600.0)));
        assert_eq!(s.width, px(384.0));
        assert_eq!(s.height, px(544.0));
    }

    #[test]
    fn fit_main_window_size_reclaims_height_when_screen_grows() {
        // 屏幕变回足够大时恢复完整偏好高度（运行中改回高分辨率或换大屏）
        let small = fit_main_window_size(size(px(480.0), px(878.0)), size(px(1280.0), px(672.0)));
        let large = fit_main_window_size(size(px(480.0), px(878.0)), size(px(1920.0), px(1040.0)));
        assert_eq!(small.height, px(616.0));
        assert_eq!(large.height, px(878.0));
    }
}
