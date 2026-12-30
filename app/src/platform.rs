//! Win32 小工具：键鼠空闲检测、开机自启（注册表 Run 项）、单实例锁。

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;

use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetForegroundWindow, GetWindowLongPtrW, IsIconic, SW_RESTORE, SW_SHOW,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, SwitchToThisWindow, WS_CAPTION, WS_THICKFRAME,
};

const RUN_KEY: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const AUTOSTART_VALUE_NAME: windows::core::PCWSTR = w!("HealthReminder");

/// 用户距离最后一次键鼠输入的空闲秒数（GetLastInputInfo，Windows 专用）。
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
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_QUERY_VALUE, &mut hkey).is_err() {
            return false;
        }
        let mut size: u32 = 0;
        let res = RegQueryValueExW(hkey, AUTOSTART_VALUE_NAME, None, None, None, Some(&mut size));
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
            if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_SET_VALUE, &mut hkey).is_ok() {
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

/// 单实例锁：独占打开 `instance.lock`（share_mode = 0），第二个实例打不开就直接退出。
/// 进程退出后锁自动释放；锁文件本身留着没关系。
pub struct InstanceLock {
    _file: File,
}

pub fn acquire_single_instance() -> Option<InstanceLock> {
    let dir = crate::config::Config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("instance.lock");
    match OpenOptions::new()
        .write(true)
        .create(true)
        .share_mode(0)
        .open(&path)
    {
        Ok(file) => Some(InstanceLock { _file: file }),
        Err(_) => None,
    }
}

/// 取一个 GPUI 窗口对应的原生 HWND（Windows 专用）；取不到返回 0。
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
