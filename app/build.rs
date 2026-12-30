//! 构建脚本：把 `assets/brand/app.ico` 编译进 exe 资源，
//! 这样资源管理器 / 任务栏 / 窗口标题栏都能显示应用图标。
//!
//! 图标本身由 `tools/icon-gen` 从 `assets/brand/icon.svg` 生成（见那个目录的说明）。

fn main() {
    println!("cargo:rerun-if-changed=assets/brand/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/brand/app.ico");
    if let Err(err) = res.compile() {
        // 图标只是锦上添花：没有 rc.exe 之类的情况不让整个构建失败
        println!("cargo:warning=嵌入 exe 图标失败（不影响运行）: {err}");
    }
}
