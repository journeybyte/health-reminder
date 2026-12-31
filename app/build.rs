//! 构建脚本：把 `assets/brand/app.ico` 编译进 exe 资源，
//! 这样资源管理器 / 任务栏 / 窗口标题栏都能显示应用图标。
//!
//! 图标本身由 `tools/icon-gen` 从 `assets/brand/icon.svg` 生成（见那个目录的说明）。
//!
//! 注意：`winresource` 只在 Windows 的构建依赖里（见 Cargo.toml 的
//! `[target.'cfg(windows)'.build-dependencies]`），所以引用它的代码必须用
//! `#[cfg(windows)]` 在**编译期**裁掉——只在运行时判断 CARGO_CFG_TARGET_OS 不够，
//! 否则 macOS 上编译 build.rs 时会因为找不到 `winresource` 这个 crate 而失败。

fn main() {
    println!("cargo:rerun-if-changed=assets/brand/app.ico");

    #[cfg(windows)]
    {
        // 构建脚本跑在宿主平台：Windows 宿主才需要嵌入 Windows 资源
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/brand/app.ico");
            // 版本信息：单文件 exe 直接分发时，文件属性里带上产品名与版权声明（MIT）
            // （FileVersion / ProductVersion 默认取 CARGO_PKG_VERSION，无需重复设置）
            res.set("ProductName", "Health Reminder");
            res.set("FileDescription", "Health Reminder");
            res.set("OriginalFilename", "health-reminder.exe");
            res.set(
                "LegalCopyright",
                "Copyright (c) 2026 journeybyte · MIT License",
            );
            if let Err(err) = res.compile() {
                // 图标只是锦上添花：没有 rc.exe 之类的情况不让整个构建失败
                println!("cargo:warning=嵌入 exe 图标失败（不影响运行）: {err}");
            }
        }
    }
}
