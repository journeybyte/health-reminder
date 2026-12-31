//! 平台相关小工具（Windows + macOS 两套实现）：
//! 键鼠空闲检测、开机自启、单实例锁、窗口置前、提醒弹窗的去边框处理。
//!
//! - Windows：Win32（`GetLastInputInfo`、HKCU Run 注册表、`share_mode(0)` 锁、HWND 置前、去掉 `WS_CAPTION`）
//! - macOS：CoreGraphics（`CGEventSourceSecondsSinceLastEventType`）、LaunchAgent plist、`File::try_lock` 文件锁；
//!   窗口置前走 GPUI 的 `Window::activate_window()`（见 `main.rs`），没有 HWND 相关操作

use std::fs::{File, OpenOptions};

// ---------------------------------------------------------------------------
// 跨平台：单实例锁
// ---------------------------------------------------------------------------

/// 单实例锁：拿不到锁说明已经有一个实例在跑。
/// 进程退出后锁自动释放；锁文件本身留着没关系。
pub struct InstanceLock {
    _file: File,
}

pub fn acquire_single_instance() -> Option<InstanceLock> {
    let dir = crate::config::Config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("instance.lock");

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        match OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false) // 锁文件内容无关紧要，只借独占打开做单实例标记
            .share_mode(0) // 独占：第二个实例打不开就直接退出
            .open(&path)
        {
            Ok(file) => Some(InstanceLock { _file: file }),
            Err(_) => None,
        }
    }

    #[cfg(not(windows))]
    {
        // macOS / Unix：用标准库的文件锁（Rust 1.89+ 稳定），拿不到锁说明已有实例
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .ok()?;
        match file.try_lock() {
            Ok(()) => Some(InstanceLock { _file: file }),
            Err(_) => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Windows 实现
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod windows_impl {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey,
        RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetForegroundWindow, GetWindowLongPtrW, IsIconic, SW_RESTORE, SW_SHOW,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW,
        SetWindowPos, ShowWindow, SwitchToThisWindow, WS_CAPTION, WS_THICKFRAME,
    };
    use windows::core::w;

    const RUN_KEY: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const AUTOSTART_VALUE_NAME: windows::core::PCWSTR = w!("HealthReminder");

    /// 用户距离最后一次键鼠输入的空闲秒数（GetLastInputInfo）。
    pub fn idle_secs() -> u64 {
        use windows::Win32::System::SystemInformation::GetTickCount64;
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

        unsafe {
            let mut lii = LASTINPUTINFO {
                cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            if GetLastInputInfo(&mut lii).as_bool() {
                // dwTime 用的是 32 位 GetTickCount 时钟，取低 32 位相减并允许回绕
                let now = (GetTickCount64() & 0xFFFF_FFFF) as u32;
                let elapsed_ms = now.wrapping_sub(lii.dwTime);
                (elapsed_ms / 1000) as u64
            } else {
                0
            }
        }
    }

    /// 当前是否已设置开机自启（HKCU\...\Run 下存在 HealthReminder 值）。
    pub fn autostart_enabled() -> bool {
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_QUERY_VALUE, &mut hkey).is_err()
            {
                return false;
            }
            let mut size: u32 = 0;
            let res = RegQueryValueExW(
                hkey,
                AUTOSTART_VALUE_NAME,
                None,
                None,
                None,
                Some(&mut size),
            );
            let ok = res.is_ok() && size > 0;
            let _ = RegCloseKey(hkey);
            ok
        }
    }

    /// 打开 / 关闭开机自启（只写当前用户的 Run 项，不需要管理员权限）。
    pub fn set_autostart(enabled: bool) -> bool {
        unsafe {
            if !enabled {
                let mut hkey = HKEY::default();
                if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_SET_VALUE, &mut hkey).is_ok()
                {
                    let _ = RegDeleteValueW(hkey, AUTOSTART_VALUE_NAME);
                    let _ = RegCloseKey(hkey);
                }
                return true;
            }

            let mut hkey = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_SET_VALUE, &mut hkey).is_err() {
                return false;
            }
            let exe = std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let command = format!("\"{exe}\" --autostart");
            // REG_SZ 需要 UTF-16（含结尾 NUL）的字节切片
            let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            let res = RegSetValueExW(hkey, AUTOSTART_VALUE_NAME, None, REG_SZ, Some(bytes));
            let _ = RegCloseKey(hkey);
            res.is_ok()
        }
    }

    /// 取一个 GPUI 窗口对应的原生 HWND；取不到返回 0。
    ///
    /// 注意：`gpui::Window` 自己有个同名方法 `window_handle()` 返回 GPUI 的 `AnyWindowHandle`，
    /// 会优先于 trait 方法被选中，所以这里显式用 `HasWindowHandle::window_handle` 调，
    /// 才能拿到 raw-window-handle 的原生窗口句柄。
    pub fn window_hwnd(window: &gpui::Window) -> isize {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(w)) => w.hwnd.get(),
            _ => 0,
        }
    }

    /// 把主页面窗口带到最前：最小化时先还原，再请求切到前台。
    /// `SetForegroundWindow` 受 Windows 前台锁限制（用户正在别的程序里打字时可能被拒），
    /// 失败就再用 `SwitchToThisWindow` 兜底；返回最终是否已在最前。
    pub fn bring_to_front(hwnd: isize) -> bool {
        if hwnd == 0 {
            return false;
        }
        unsafe {
            let h = HWND(hwnd as *mut core::ffi::c_void);
            // 最小化 → 还原；否则只是普通显示
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            } else {
                let _ = ShowWindow(h, SW_SHOW);
            }
            let _ = SetForegroundWindow(h);
            if GetForegroundWindow() != h {
                SwitchToThisWindow(h, true);
            }
            GetForegroundWindow() == h
        }
    }

    /// 去掉提醒弹窗窗口上的「标题栏」样式（WS_CAPTION / WS_THICKFRAME）。
    ///
    /// 为什么需要：GPUI 的 PopUp 窗口创建后仍带着 WS_CAPTION 样式，Windows 11 会给
    /// 这种窗口的顶边画一条 1px 的高亮线；弹窗是无边框透明圆角卡片，这条线会露在
    /// 卡片圆角外面，看起来像“上面多了一条线”。把标题栏相关样式去掉并让系统重算
    /// 窗口框架（不改位置 / 大小 / 层级）即可消除。
    pub fn strip_popup_frame(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        use windows::Win32::Foundation::{POINT, RECT};
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
        unsafe {
            let h = HWND(hwnd as *mut core::ffi::c_void);
            // 先记下“现在客户区”的屏幕矩形 = 卡片本来应该占据的位置/大小
            // （带标题栏样式时窗口外框比客户区大一圈；去掉样式后客户区会变成整个窗口）
            let mut cr = RECT::default();
            let mut origin = POINT { x: 0, y: 0 };
            let _ = GetClientRect(h, &mut cr);
            let _ = ClientToScreen(h, &mut origin);

            let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
            let masked = style & !(WS_CAPTION.0 | WS_THICKFRAME.0);
            if masked != style {
                SetWindowLongPtrW(h, GWL_STYLE, masked as isize);
                // 重算窗口框架，并把窗口收缩到原客户区大小、不动它原本的位置 → 卡片视觉位置不变
                let _ = SetWindowPos(
                    h,
                    None,
                    origin.x,
                    origin.y,
                    cr.right - cr.left,
                    cr.bottom - cr.top,
                    SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    /// 系统界面语言：中文（简 / 繁）→ Zh，其它 → En（界面文案只有中英两套）
    pub fn system_language() -> crate::i18n::Lang {
        use crate::i18n::Lang;
        use windows::Win32::Globalization::GetUserDefaultUILanguage;
        let langid = unsafe { GetUserDefaultUILanguage() };
        // LANGID 低 10 位是主语言 ID：0x04 = LANG_CHINESE（zh-CN / zh-TW / zh-HK 都算）
        if langid & 0x3FF == 0x04 {
            Lang::Zh
        } else {
            Lang::En
        }
    }
}

#[cfg(windows)]
pub use windows_impl::{
    autostart_enabled, bring_to_front, idle_secs, set_autostart, strip_popup_frame,
    system_language, window_hwnd,
};

// ---------------------------------------------------------------------------
// macOS 实现
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod macos_impl {
    use std::path::PathBuf;

    /// LaunchAgent 的 Label，也是 plist 文件名
    const AGENT_LABEL: &str = "com.journeybyte.health-reminder";

    /// 距离最后一次键鼠输入的秒数：CoreGraphics 的
    /// `CGEventSourceSecondsSinceLastEventType(kCGEventSourceStateHIDSystemState, kCGAnyInputEventType)`。
    pub fn idle_secs() -> u64 {
        #[link(name = "CoreGraphics", kind = "framework")]
        unsafe extern "C" {
            fn CGEventSourceSecondsSinceLastEventType(state: u32, event_type: u32) -> f64;
        }
        // kCGEventSourceStateHIDSystemState = 1（HID 系统级，含键鼠）；kCGAnyInputEventType = 0xFFFFFFFF
        const HID_SYSTEM_STATE: u32 = 1;
        const ANY_INPUT_EVENT: u32 = 0xFFFF_FFFF;
        unsafe {
            let secs = CGEventSourceSecondsSinceLastEventType(HID_SYSTEM_STATE, ANY_INPUT_EVENT);
            if secs.is_finite() && secs > 0.0 {
                secs as u64
            } else {
                0
            }
        }
    }

    fn agent_plist_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library/LaunchAgents")
                .join(format!("{AGENT_LABEL}.plist")),
        )
    }

    /// 开机自启 = 当前用户的 LaunchAgents 目录里有我们的 plist。
    /// （LaunchAgent 的 RunAtLoad 会在下次登录时以 `--autostart` 启动，不需要管理员权限）
    pub fn autostart_enabled() -> bool {
        agent_plist_path().map(|p| p.exists()).unwrap_or(false)
    }

    pub fn set_autostart(enabled: bool) -> bool {
        let Some(path) = agent_plist_path() else {
            return false;
        };
        if !enabled {
            return match std::fs::remove_file(&path) {
                Ok(()) => true,
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            };
        }
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let exe = exe.display().to_string();
        // 极简 XML 转义（路径通常没特殊字符，稳妥起见）
        let exe_xml = exe
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{AGENT_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe_xml}</string>
    <string>--autostart</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#
        );
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&path, plist).is_ok()
    }

    /// macOS 没有 HWND：窗口置前走 GPUI 的 `Window::activate_window()`（见 main.rs）
    pub fn window_hwnd(_window: &gpui::Window) -> isize {
        0
    }
    pub fn strip_popup_frame(_hwnd: isize) {}

    /// 系统首选语言：CoreFoundation 的 `CFLocaleCopyPreferredLanguages()` 第一项，zh* → Zh，其它 → En
    pub fn system_language() -> crate::i18n::Lang {
        use crate::i18n::Lang;
        use core::ffi::c_void;

        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFLocaleCopyPreferredLanguages() -> *const c_void;
            fn CFArrayGetCount(array: *const c_void) -> isize;
            fn CFArrayGetValueAtIndex(array: *const c_void, idx: isize) -> *const c_void;
            /// CoreFoundation 的 Boolean 是 unsigned char（不是 Rust 的 bool）
            fn CFStringGetCString(
                string: *const c_void,
                buffer: *mut u8,
                buffer_size: isize,
                encoding: u32,
            ) -> u8;
            fn CFRelease(cf: *const c_void);
        }

        unsafe {
            let languages = CFLocaleCopyPreferredLanguages();
            if languages.is_null() {
                return Lang::En;
            }
            let mut lang = Lang::En;
            if CFArrayGetCount(languages) > 0 {
                let first = CFArrayGetValueAtIndex(languages, 0);
                if !first.is_null() {
                    let mut buf = [0u8; 32];
                    // kCFStringEncodingUTF8 = 0x08000100
                    if CFStringGetCString(first, buf.as_mut_ptr(), buf.len() as isize, 0x0800_0100)
                        != 0
                    {
                        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                        if let Ok(tag) = std::str::from_utf8(&buf[..len]) {
                            // 形如 "zh-Hans-CN" / "zh-Hant-TW" / "en-US"
                            if tag.to_ascii_lowercase().starts_with("zh") {
                                lang = Lang::Zh;
                            }
                        }
                    }
                }
            }
            CFRelease(languages);
            lang
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos_impl::{
    autostart_enabled, idle_secs, set_autostart, strip_popup_frame, system_language, window_hwnd,
};

// ---------------------------------------------------------------------------
// 其它平台（目前不发布）：用 LANG 环境变量粗略判断
// ---------------------------------------------------------------------------

#[cfg(not(any(windows, target_os = "macos")))]
pub fn system_language() -> crate::i18n::Lang {
    use crate::i18n::Lang;
    if let Ok(l) = std::env::var("LANG") {
        if l.to_ascii_lowercase().starts_with("zh") {
            return Lang::Zh;
        }
    }
    Lang::En
}
